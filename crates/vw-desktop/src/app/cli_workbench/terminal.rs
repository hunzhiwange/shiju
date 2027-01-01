use std::time::{Duration, Instant};

use desktop_terminal::attached::AttachedTerminal;
use iced::{Task, Theme, widget, window};
use vw_api_types::cli_workbench::{
    CliWorkbenchError, CliWorkbenchErrorCode as Code, CliWorkbenchProcessState as Process,
    CliWorkbenchTarget, CliWorkbenchTerminalInput, CliWorkbenchTerminalOutput,
    CliWorkbenchTerminalSize,
};

use super::{
    Message, Project, SessionKey, Workbench,
    update::{Action, client, current_scope, response, workbench_request},
};

const POLL_WAIT_MS: u64 = 5_000;
const BURST_FRAME_INTERVAL: Duration = Duration::from_millis(8);
const TERMINAL_POLL_BASE_MS: u64 = 16;
const TERMINAL_POLL_MAX_MS: u64 = 250;
const TERMINAL_POLL_MAX_BACKOFF_STREAK: u8 = 4;

#[derive(Default)]
pub(super) struct Attachment {
    pub(super) view: Option<AttachedTerminal>,
    pub(super) error: Option<&'static str>,
    pub(super) truncated: bool,
    pub(super) fresh: bool,
    pub(super) suppress_initial_focus: bool,
    pub(super) reading: bool,
    pub(super) finished: bool,
    pending_paste: Option<String>,
    writing: bool,
    connected: bool,
    retry_at: Option<Instant>,
    failures: u8,
    last_output_at: Option<Instant>,
    burst_frames: u8,
    idle_poll_streak: u8,
    size: Option<CliWorkbenchTerminalSize>,
    size_pending: bool,
}

impl Attachment {
    pub(super) fn recovered() -> Self {
        Self { suppress_initial_focus: true, ..Self::default() }
    }

    pub(super) fn has_live_output(&self) -> bool {
        self.connected && self.view.as_ref().is_some_and(|view| view.cursor() > 0)
    }

    pub(super) fn output_changes_view(
        &self,
        widget: &widget::Id,
        cursor: u64,
        result: &Result<CliWorkbenchTerminalOutput, CliWorkbenchError>,
    ) -> bool {
        let Some(view) = &self.view else { return false };
        if view.widget_id() != *widget {
            return false;
        }
        let Ok(output) = result else { return true };
        // Even an empty read can flush a synchronized terminal frame or restore a connection.
        !self.connected
            || self.error.is_some()
            || view.sync_timeout().is_some()
            || !output.bytes.is_empty()
            || output.finished
            || output.truncated
            || view.cursor() != cursor
            || output.start != cursor
            || output.next != cursor
    }

    pub(super) fn poll_interval(&self) -> Duration {
        let shift = self.idle_poll_streak.min(TERMINAL_POLL_MAX_BACKOFF_STREAK);
        let millis = (TERMINAL_POLL_BASE_MS << shift).min(TERMINAL_POLL_MAX_MS);
        Duration::from_millis(millis)
    }

    pub(super) fn reset_idle_poll_backoff(&mut self) {
        self.idle_poll_streak = 0;
    }

    pub(super) fn waiting_to_retry(&self) -> bool {
        self.retry_at.is_some_and(|deadline| Instant::now() < deadline)
    }

    pub(super) fn retry_now(&mut self) {
        self.retry_at = None;
        self.failures = 0;
        self.idle_poll_streak = 0;
    }

    fn schedule_retry(&mut self) {
        let delay = Duration::from_millis(500 << self.failures.min(4));
        self.failures = self.failures.saturating_add(1);
        self.retry_at = Some(Instant::now() + delay);
    }

    fn disconnect(&mut self) {
        self.connected = false;
        self.pending_paste = None;
        self.last_output_at = None;
        self.burst_frames = 0;
        self.size_pending = self.size.is_some();
        if let Some(view) = &mut self.view {
            view.take_input();
        }
    }
}

pub(super) fn paste_prompt(
    state: &mut Workbench,
    id: window::Id,
    key: SessionKey,
    prompt: String,
) -> Task<Message> {
    let prompt = prompt.replace("\r\n", "\n").replace('\r', "\n");
    let framing = 12;
    if prompt.len() > vw_api_types::cli_workbench::CLI_WORKBENCH_MAX_TERMINAL_INPUT - framing {
        state.error = Some("终端输入过长，已丢弃");
        return Task::none();
    }
    if !state.terminal_available
        || !state.projects.get(&key.project).is_some_and(|project| {
            !project.disconnected
                && project.tabs.get(&key.session).is_some_and(|tab| {
                    tab.session.capabilities.terminal
                        && tab.can_send()
                        && tab.terminal.pending_paste.is_none()
                })
        })
        || !state.locate(&key)
    {
        return Task::none();
    }
    let Some(tab) = state.tab_mut(&key) else { return Task::none() };
    tab.terminal.pending_paste = Some(prompt);
    tab.terminal.reset_idle_poll_backoff();
    state.dialog = None;
    Task::batch([focus(state), flush(state, id, key)])
}

fn visible(state: &Workbench, key: &SessionKey) -> bool {
    state.selected.as_ref() == Some(&key.project)
        && state.projects.get(&key.project).is_some_and(|project| {
            project
                .tabs
                .get(&key.session)
                .is_some_and(|tab| project.panes.is_visible_tab(tab.view_id))
        })
}

fn writable(state: &Workbench, key: &SessionKey) -> bool {
    state.selected.as_ref() == Some(&key.project)
        && state.projects.get(&key.project).is_some_and(|project| {
            !project.disconnected
                && project.tabs.get(&key.session).is_some_and(|tab| {
                    state.pty_available(&tab.session.target)
                        && project.layout_with_tab(tab.view_id).is_some_and(|group| {
                            (group == project.active_layout
                                || (state.surface == super::Surface::Terminal
                                    && project.selected_gateway_layouts.contains(&group)))
                                && project
                                    .layout_panes(group)
                                    .is_some_and(|panes| panes.is_visible_tab(tab.view_id))
                        })
                })
        })
}

pub(super) fn focus(state: &Workbench) -> Task<Message> {
    let Some(project) = state.selected.as_ref().and_then(|id| state.projects.get(id)) else {
        return Task::none();
    };
    let Some(view) = project.active_tab().and_then(|tab| tab.terminal.view.as_ref()) else {
        return Task::none();
    };
    iced_term::TerminalView::focus(view.widget_id())
}

impl Project {
    pub(super) fn visible_tabs(&self, groups: &[u64]) -> Vec<(u64, u64, bool)> {
        let mut tabs = Vec::new();
        for &group in groups {
            let Some(panes) = self.layout_panes(group) else { continue };
            for (pane, state) in panes.grid.iter() {
                if let Some(id) = state.active_id.filter(|&id| panes.is_visible_tab(id)) {
                    tabs.push((id, group, *pane == panes.focused));
                }
            }
        }
        tabs
    }
}

pub(super) fn tick(
    state: &mut Workbench,
    id: window::Id,
    theme: &Theme,
    groups: &[u64],
    allow_focus: bool,
) -> Task<Message> {
    let Some(project) = state.selected.clone() else {
        return Task::none();
    };
    let gateway = client(state);
    let native_available = state.terminal_available;
    let ssh_available = state.ssh.catalog.is_some();
    let Some(current) = state.projects.get_mut(&project) else { return Task::none() };
    let gateway = gateway.filter(|_| !current.disconnected);

    let mut tasks = Vec::new();
    let generation = state.scope_generation;
    for (view_id, group, focused_pane) in current.visible_tabs(groups) {
        let Some((session, tab)) = current.tabs.iter_mut().find(|(_, tab)| tab.view_id == view_id)
        else {
            continue;
        };
        if let Some(view) = &mut tab.terminal.view {
            view.set_theme(theme);
        }
        let Some(gateway) = &gateway else { continue };
        let available = if matches!(tab.session.target, CliWorkbenchTarget::Ssh { .. }) {
            ssh_available
        } else {
            native_available
        };
        if !available
            || tab.missing
            || !tab.session.capabilities.terminal
            || tab.session.state == Process::Disconnected
        {
            continue;
        }
        let terminal = &mut tab.terminal;
        let focus_new = allow_focus
            && terminal.view.is_none()
            && !terminal.suppress_initial_focus
            && group == current.active_layout
            && focused_pane
            && state.dialog.is_none();
        let fresh = terminal.fresh;
        let waiting_to_retry = terminal.waiting_to_retry();
        let view = terminal.view.get_or_insert_with(|| {
            let view = AttachedTerminal::new(tab.session.directory.as_str().into(), theme, fresh);
            match &tab.session.target {
                CliWorkbenchTarget::ManagedCodex { .. } => view.with_adaptive_backgrounds(),
                CliWorkbenchTarget::NativeCli { app_id } if app_id == super::CODEX_APP_ID => {
                    view.with_adaptive_backgrounds()
                }
                _ => view,
            }
        });
        if focus_new {
            tasks.push(iced_term::TerminalView::focus(view.widget_id()));
        }
        if terminal.reading || terminal.finished || waiting_to_retry {
            continue;
        }
        terminal.reading = true;
        let cursor = view.cursor();
        let widget = view.widget_id();
        let wait_ms = poll_wait_ms(terminal.connected, view);
        let key = SessionKey { project: project.clone(), session: session.clone() };
        tasks.push(spawn_poll(
            gateway.clone(),
            id,
            generation,
            key,
            widget,
            cursor,
            wait_ms,
            Duration::ZERO,
        ));
    }
    Task::batch(tasks)
}

fn poll_wait_ms(connected: bool, view: &AttachedTerminal) -> u64 {
    if !connected {
        return 0;
    }
    match view.sync_timeout() {
        Some(deadline) => deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
            .clamp(1, u128::from(POLL_WAIT_MS)) as u64,
        None => POLL_WAIT_MS,
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_poll(
    gateway: vw_gateway_client::GatewayClient,
    id: window::Id,
    generation: u64,
    key: SessionKey,
    widget: widget::Id,
    cursor: u64,
    wait_ms: u64,
    delay: Duration,
) -> Task<Message> {
    Task::perform(
        async move {
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            let mut result = workbench_request(
                wait_ms,
                gateway.cli_workbench_terminal_poll(&key.project, &key.session, cursor, wait_ms),
            )
            .await;
            // Re-read the same cursor across transient transport hiccups without replaying writes.
            for backoff in
                [Duration::from_millis(50), Duration::from_millis(150), Duration::from_millis(400)]
            {
                let Err(error) = &result else { break };
                if !super::update::transient_gateway_error(error.code) {
                    break;
                }
                tokio::time::sleep(backoff).await;
                result = workbench_request(
                    0,
                    gateway.cli_workbench_terminal_read(&key.project, &key.session, cursor),
                )
                .await;
            }
            (key, result)
        },
        move |(key, result)| {
            response(id, generation, Action::TerminalOutput(key, widget.clone(), cursor, result))
        },
    )
}

pub(super) fn output(
    state: &mut Workbench,
    id: window::Id,
    key: SessionKey,
    widget: widget::Id,
    cursor: u64,
    result: Result<CliWorkbenchTerminalOutput, CliWorkbenchError>,
    surface_visible: bool,
) -> Task<Message> {
    let reply = surface_visible && writable(state, &key);
    let Some(tab) = state.tab_mut(&key) else { return Task::none() };
    let terminal = &mut tab.terminal;
    if terminal.view.as_ref().is_none_or(|view| view.widget_id() != widget) {
        return Task::none();
    }
    terminal.reading = false;
    let running = tab.session.state == Process::Running;
    let was_exited = tab.session.state == Process::Exited;
    let exited = match result {
        Ok(output) => {
            if !terminal.view.as_mut().is_some_and(|view| {
                view.apply_output(
                    cursor,
                    output.start,
                    output.next,
                    &output.bytes,
                    output.truncated,
                    reply && !output.finished && running,
                )
            }) {
                terminal.disconnect();
                terminal.error = Some("终端输出无效");
                terminal.schedule_retry();
                return Task::none();
            }
            let now = Instant::now();
            if !output.bytes.is_empty() {
                if terminal
                    .last_output_at
                    .is_some_and(|prev| now.saturating_duration_since(prev) < BURST_FRAME_INTERVAL)
                {
                    terminal.burst_frames = terminal.burst_frames.saturating_add(1);
                } else {
                    terminal.burst_frames = 1;
                }
                terminal.last_output_at = Some(now);
                terminal.idle_poll_streak = 0;
            } else {
                terminal.burst_frames = 0;
                if !output.finished {
                    terminal.idle_poll_streak = terminal
                        .idle_poll_streak
                        .saturating_add(1)
                        .min(TERMINAL_POLL_MAX_BACKOFF_STREAK);
                }
            }
            let next_idle_streak = terminal.idle_poll_streak;
            terminal.retry_now();
            terminal.idle_poll_streak = next_idle_streak;
            terminal.connected = reply && !output.finished;
            terminal.finished = output.finished;
            terminal.truncated |= output.truncated;
            if matches!(terminal.error, Some("终端连接已断开" | "终端输出无效")) {
                terminal.error = None;
            }
            if output.finished {
                terminal.pending_paste = None;
                tab.session.state = Process::Exited;
            }
            output.finished && !was_exited
        }
        Err(error) => {
            if cursor > 0 && error.code == Code::InvalidRequest {
                *terminal = Attachment::default();
                return if surface_visible {
                    Task::done(Message::CliWorkbench(Box::new(
                        state.surface.event(super::Event::TerminalTick),
                    )))
                } else {
                    Task::none()
                };
            }
            terminal.disconnect();
            if error.code == Code::Closed {
                terminal.finished = true;
                terminal.error = None;
                tab.session.state = Process::Exited;
                return Task::none();
            }
            terminal.error = Some("终端连接已断开");
            terminal.schedule_retry();
            if error.code == Code::NotFound && !was_exited {
                tab.session.state = Process::Disconnected;
                let should_recover = tab.recovery.as_ref().is_some_and(|record| {
                    matches!(
                        record.status,
                        vw_api_types::cli_workbench::CliWorkbenchRecoveryStatus::Attached
                            | vw_api_types::cli_workbench::CliWorkbenchRecoveryStatus::Starting
                            | vw_api_types::cli_workbench::CliWorkbenchRecoveryStatus::Reopened
                    )
                });
                if should_recover {
                    tab.missing = true;
                }
                if should_recover
                    && cfg!(target_os = "macos")
                    && client(state).is_some_and(|gateway| gateway.endpoint().is_loopback())
                    && state.projects.get(&key.project).is_some_and(|p| !p.recovery_pending)
                {
                    return Task::done(Message::CliWorkbench(Box::new(super::Event::Recovery(
                        super::recovery::Event::Command(
                            state.surface,
                            state.scope_generation,
                            key.project,
                            vw_api_types::cli_workbench::CliWorkbenchRecoveryAction::Automatic,
                        ),
                    ))));
                }
            }
            return Task::none();
        }
    };
    if !surface_visible {
        terminal.size_pending = terminal.size.is_some();
    }
    if exited {
        state.epoch = state.epoch.wrapping_add(1);
    }
    if surface_visible {
        let write = flush(state, id, key.clone());
        let read = continue_reading(state, id, key);
        Task::batch([write, read])
    } else {
        Task::none()
    }
}

fn continue_reading(state: &mut Workbench, id: window::Id, key: SessionKey) -> Task<Message> {
    let tab_visible = match state.surface {
        super::Surface::Workbench => visible(state, &key),
        super::Surface::Terminal => state.selected.as_ref() == Some(&key.project),
    };
    if !tab_visible {
        return Task::none();
    }
    let Some(gateway) = client(state) else { return Task::none() };
    let generation = state.scope_generation;
    let native_available = state.terminal_available;
    let ssh_available = state.ssh.catalog.is_some();
    let Some(project) = state.projects.get_mut(&key.project) else { return Task::none() };
    if project.disconnected {
        return Task::none();
    }
    let Some(tab) = project.tabs.get_mut(&key.session) else { return Task::none() };
    let available = if matches!(tab.session.target, CliWorkbenchTarget::Ssh { .. }) {
        ssh_available
    } else {
        native_available
    };
    if !available
        || tab.missing
        || !tab.session.capabilities.terminal
        || tab.session.state == Process::Disconnected
        || tab.terminal.reading
        || tab.terminal.finished
    {
        return Task::none();
    }
    let Some(view) = tab.terminal.view.as_ref() else { return Task::none() };
    let cursor = view.cursor();
    let widget = view.widget_id();
    let wait_ms = poll_wait_ms(tab.terminal.connected, view);
    let delay = if tab.terminal.burst_frames >= 3 { BURST_FRAME_INTERVAL } else { Duration::ZERO };
    tab.terminal.reading = true;
    spawn_poll(gateway, id, generation, key, widget, cursor, wait_ms, delay)
}

pub(super) fn event(
    state: &mut Workbench,
    id: window::Id,
    key: SessionKey,
    event: iced_term::Event,
) -> Task<Message> {
    use iced_term::{BackendCommand as Command, Event, MouseButton};

    if !visible(state, &key) {
        return Task::none();
    }
    let Event::BackendCall(event_id, ref command) = event;
    let resize = matches!(command, Command::Resize(..));
    let scrollbar = matches!(command, Command::ScrollTo(..));
    let scroll = scrollbar || matches!(command, Command::WheelScroll { .. });
    if state.dialog.is_some() && !resize {
        return Task::none();
    }
    let clicked = matches!(command, Command::SelectStart(..))
        || matches!(
            command,
            Command::MouseReport(
                MouseButton::LeftButton | MouseButton::MiddleButton | MouseButton::RightButton,
                _,
                _,
                true
            )
        );

    let Some(project) = state.projects.get_mut(&key.project) else { return Task::none() };
    if project
        .tabs
        .get(&key.session)
        .and_then(|tab| tab.terminal.view.as_ref())
        .is_none_or(|view| view.terminal().id != event_id)
    {
        return Task::none();
    }
    if clicked {
        project.select(&key.session);
    }
    let active = project.active_tab().is_some_and(|tab| tab.session.id == key.session);
    if !resize && !scroll && !active {
        return Task::none();
    }
    let project_directory = (!project.directory.is_empty()).then(|| project.directory.clone());
    let Some(tab) = project.tabs.get_mut(&key.session) else { return Task::none() };
    tab.terminal.reset_idle_poll_backoff();
    let Some(view) = tab.terminal.view.as_mut() else { return Task::none() };
    if let iced_term::actions::Action::OpenPath(path) = view.handle(event) {
        if matches!(tab.session.target, CliWorkbenchTarget::Ssh { .. }) {
            return Task::none();
        }
        let directory = view
            .terminal()
            .working_directory()
            .filter(|dir| !dir.as_os_str().is_empty())
            .or_else(|| {
                (!tab.session.directory.is_empty())
                    .then(|| std::path::PathBuf::from(&tab.session.directory))
            })
            .or_else(|| project_directory.map(std::path::PathBuf::from));
        return crate::app::message::terminal::open_path_with_goto(
            Some(&mut state.pending_preview_goto),
            &path,
            directory.as_deref(),
        );
    }
    if scrollbar {
        return Task::none();
    }
    let wake_reconnect = writable(state, &key)
        && state.tab_mut(&key).is_some_and(|tab| {
            if !tab.terminal.connected
                && !tab.terminal.reading
                && !tab.terminal.finished
                && !tab.stopping
                && tab.session.state == Process::Running
            {
                tab.terminal.retry_now();
                true
            } else {
                false
            }
        });
    let focus = if clicked { focus(state) } else { Task::none() };
    let write = flush(state, id, key.clone());
    let read = if wake_reconnect { continue_reading(state, id, key) } else { Task::none() };
    Task::batch([focus, write, read])
}

pub(super) fn written(
    state: &mut Workbench,
    id: window::Id,
    key: SessionKey,
    widget: widget::Id,
    result: Result<(), CliWorkbenchError>,
    surface_visible: bool,
) -> Task<Message> {
    let Some(tab) = state.tab_mut(&key) else { return Task::none() };
    if tab.terminal.view.as_ref().is_none_or(|view| view.widget_id() != widget) {
        return Task::none();
    }
    tab.terminal.writing = false;
    if let Err(error) = result {
        if super::update::transient_gateway_error(error.code)
            && tab.session.state == Process::Running
            && !tab.terminal.finished
            && tab.terminal.connected
        {
            tab.terminal.size_pending = tab.terminal.size.is_some();
            tab.terminal.error = Some("终端连接已断开");
            return if surface_visible && !tab.terminal.reading {
                tab.terminal.retry_now();
                continue_reading(state, id, key)
            } else {
                Task::none()
            };
        }
        tab.terminal.disconnect();
        if error.code == Code::Closed {
            tab.terminal.finished = true;
            tab.terminal.error = None;
            tab.session.state = Process::Exited;
            return Task::none();
        }
        tab.terminal.schedule_retry();
        tab.terminal.error = Some(if super::update::transient_gateway_error(error.code) {
            "终端连接已断开"
        } else {
            super::update::error_label(error.code)
        });
        return Task::none();
    }
    if surface_visible {
        flush(state, id, key)
    } else {
        tab.terminal.size_pending = tab.terminal.size.is_some();
        Task::none()
    }
}

pub(super) fn backend_action(
    state: &mut Workbench,
    id: window::Id,
    key: SessionKey,
    command: iced_term::BackendCommand,
) -> Task<Message> {
    let Some(terminal_id) = state
        .tab_mut(&key)
        .and_then(|tab| tab.terminal.view.as_ref())
        .map(|view| view.terminal().id)
    else {
        return Task::none();
    };
    event(state, id, key, iced_term::Event::BackendCall(terminal_id, command))
}

fn flush(state: &mut Workbench, id: window::Id, key: SessionKey) -> Task<Message> {
    let send = writable(state, &key);
    let generation = state.scope_generation;
    let gateway = client(state);
    let Some(tab) = state.tab_mut(&key) else { return Task::none() };
    let terminal = &mut tab.terminal;
    let Some(view) = terminal.view.as_mut() else { return Task::none() };
    let connecting = !terminal.connected
        && !terminal.finished
        && !tab.stopping
        && tab.session.state == Process::Running
        && (terminal.reading || view.cursor() > 0 || terminal.fresh);
    if (terminal.writing || connecting) && send {
        return Task::none();
    }
    let (mut bytes, size, overflow) = view.take_input();
    if let Some((rows, cols)) = size {
        terminal.size = Some(CliWorkbenchTerminalSize { rows, cols });
        terminal.size_pending = true;
    }
    if overflow {
        terminal.error = Some("终端输入过长，已丢弃");
    }
    if !send
        || terminal.writing
        || !terminal.connected
        || tab.stopping
        || tab.session.state != Process::Running
    {
        return Task::none();
    }
    let Some(gateway) = gateway else { return Task::none() };
    if bytes.is_empty()
        && let Some(prompt) = terminal.pending_paste.take()
    {
        if !view.paste_prompt(prompt) {
            terminal.error = Some("终端当前无法安全粘贴这段文字");
            return Task::none();
        }
        let (pasted, _, overflow) = view.take_input();
        if overflow {
            terminal.error = Some("终端输入过长，已丢弃");
            return Task::none();
        }
        bytes = pasted;
    }
    let size = if terminal.size_pending { terminal.size } else { None };
    if bytes.is_empty() && size.is_none() {
        return Task::none();
    }
    let widget = view.widget_id();
    if !current_scope(state) {
        return Task::none();
    }
    let Some(tab) = state.tab_mut(&key) else { return Task::none() };
    tab.terminal.writing = true;
    tab.terminal.size_pending = false;
    tab.terminal.reset_idle_poll_backoff();
    if !overflow {
        tab.terminal.error = None;
    }
    Task::perform(
        async move {
            let input = CliWorkbenchTerminalInput { bytes, size };
            let result = workbench_request(
                0,
                gateway.cli_workbench_terminal_write(&key.project, &key.session, &input),
            )
            .await;
            (key, result)
        },
        move |(key, result)| {
            response(id, generation, Action::TerminalWritten(key, widget.clone(), result))
        },
    )
}

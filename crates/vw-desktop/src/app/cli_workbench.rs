use std::collections::{BTreeMap, HashMap, HashSet};

use desktop_chat_input::input_panel::execution_model_picker as launch_models;
use desktop_session::message::chat::input::popovers::WorkbenchTaskMode;
use desktop_settings_providers::state::ProviderModelsSummary;
use desktop_terminal::group_order;
use desktop_terminal::message::TabCloseScope;
use desktop_terminal::panes::TerminalPanes;
use gateway_interaction::PendingPermissionRequestDto;
use iced::{
    Task,
    widget::{pane_grid, text_editor},
    window,
};
use vw_api_types::cli_workbench::{
    CliWorkbenchDeliveryCapability, CliWorkbenchDraft, CliWorkbenchError, CliWorkbenchMessage,
    CliWorkbenchMessageState, CliWorkbenchNativeApp, CliWorkbenchProcessState as Process,
    CliWorkbenchSession, CliWorkbenchTarget, SshSessionSurface,
};

use super::{App, Message};

mod collaboration;
mod composer;
mod composer_context;
mod conversation;
pub(crate) mod history;
mod launch_preferences;
mod native;
pub(in crate::app) mod recovery;
mod ssh;
mod terminal;
mod update;
mod view;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) mod voice;
pub(in crate::app) mod workspace;

pub(crate) use launch_preferences::LaunchPreferences;
pub(super) use update::{native_app_id, open_resource, select_directory};
pub(crate) use update::{Action, Event, load_agent_profiles};
pub(crate) use view::{
    terminal_gateway_tabs, terminal_gateway_view, terminal_launch_menu, terminal_overlay, view,
};

pub(crate) fn is_poll_event(event: &Event) -> bool {
    matches!(
        event,
        Event::Tick
            | Event::TerminalTick
            | Event::Response(
                _,
                _,
                Action::SessionsLoaded(..)
                    | Action::LegacySessionsLoaded(..)
                    | Action::SessionDetailsLoaded(..)
                    | Action::Conversation(_, conversation::Action::Loaded(_, false, _))
                    | Action::TerminalOutput(..)
            )
    )
}

const CODEX_APP_ID: &str = "codex";
pub(crate) const WORKBENCH_SIDEBAR_COLLAPSED: &str = "workbench_sidebar_collapsed";

fn recoverable_native_app(app_id: &str) -> bool {
    matches!(
        app_id,
        CODEX_APP_ID | "agy" | "claude" | "gemini" | "opencode" | "grokbuild" | "kimi" | "pi"
    )
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) enum Surface {
    #[default]
    Workbench,
    Terminal,
}

impl Surface {
    pub(crate) fn from_screen(screen: super::Screen) -> Option<Self> {
        match screen {
            super::Screen::CliWorkbench => Some(Self::Workbench),
            _ => None,
        }
    }

    pub(crate) fn state(self, app: &App) -> &Workbench {
        match self {
            Self::Workbench => &app.cli_workbench,
            Self::Terminal => &app.terminal_ssh,
        }
    }

    pub(super) fn state_mut(self, app: &mut App) -> &mut Workbench {
        match self {
            Self::Workbench => &mut app.cli_workbench,
            Self::Terminal => &mut app.terminal_ssh,
        }
    }

    fn visible(self, app: &App) -> bool {
        match self {
            Self::Workbench => app.navigation_tabs.screen == super::Screen::CliWorkbench
                || super::resource_tabs::apps::workbench_visible(app),
            Self::Terminal => terminal_panel_visible(app),
        }
    }

    // Subscriptions follow all visible panes. Dialogs, input and shell startup
    // continue to use the selected surface.
    pub(super) fn on_screen(self, app: &App) -> bool {
        use super::resource_tabs::visible;
        self.visible(app) || match self {
            Self::Workbench => visible::workbench(app),
            Self::Terminal => visible::terminal_groups(app).next().is_some(),
        }
    }

    pub(super) fn dialog_visible(self, app: &App) -> bool {
        self.visible(app)
            && match self {
                Self::Workbench => {
                    !app.navigation_panels.show_system_settings && !app.terminal.is_fullscreen
                }
                Self::Terminal => {
                    !app.terminal_ssh.terminal_project_changed(app.terminal_project_path())
                }
            }
    }

    fn reply_visible(self, app: &App) -> bool {
        self.dialog_visible(app)
            && (self == Self::Workbench
                || self.visible_groups(app).any(|group| group == app.terminal.active_group()))
    }

    fn visible_groups(self, app: &App) -> impl Iterator<Item = u64> + '_ {
        let (primary, resource) = match self {
            Self::Workbench => (
                app.cli_workbench.selected_project().map(|(_, project)| project.active_layout),
                None,
            ),
            Self::Terminal => (
                terminal_dock_visible(app).then(|| super::terminal::dock_group(app)),
                app.terminal.resource_group().filter(|_| !app.terminal.is_fullscreen),
            ),
        };
        primary.into_iter().chain(resource).filter(move |&group| {
            self == Self::Workbench
                || app.terminal_ssh.terminal_ssh_visible(app.terminal_project_path(), group)
        })
    }

    fn poll_groups(self, app: &App) -> impl Iterator<Item = u64> + '_ {
        self.visible_groups(app).chain(
            super::resource_tabs::visible::terminal_groups(app).filter(move |&group| {
                self == Self::Terminal
                    && app.terminal.resource_group() != Some(group)
                    && !(terminal_dock_visible(app) && super::terminal::dock_group(app) == group)
                    && app.terminal_ssh.terminal_ssh_visible(app.terminal_project_path(), group)
            }),
        )
    }

    pub(super) fn has_visible_terminal(self, app: &App) -> bool {
        let state = self.state(app);
        let Some((_, project)) = state.selected_project() else { return false };
        self.poll_groups(app).any(|group| {
            project.layout_panes(group).is_some_and(|panes| {
                panes.grid.iter().any(|(_, pane)| {
                    pane.active_id.and_then(|id| project.tab_for_view(id)).is_some_and(|tab| {
                        !tab.missing
                            && tab.session.capabilities.terminal
                            && state.pty_available(&tab.session.target)
                            && panes.is_visible_tab(tab.view_id)
                    })
                })
            })
        })
    }

    pub(super) fn needs_terminal_poll(self, app: &App) -> bool {
        self.active_terminal_poll_interval(app).is_some()
    }

    pub(super) fn terminal_poll_interval(self, app: &App) -> std::time::Duration {
        self.active_terminal_poll_interval(app)
            .unwrap_or_else(|| std::time::Duration::from_millis(500))
    }

    fn active_terminal_poll_interval(self, app: &App) -> Option<std::time::Duration> {
        let state = self.state(app);
        if update::client(state).is_none() {
            return None;
        }
        let (_, project) = state.selected_project()?;
        if project.disconnected {
            return None;
        }
        self.poll_groups(app)
            .filter_map(|group| project.layout_panes(group))
            .flat_map(|panes| {
                panes.grid.iter().filter_map(move |(_, pane)| {
                    pane.active_id
                        .and_then(|id| project.tab_for_view(id))
                        .filter(|tab| {
                            !tab.missing
                                && tab.session.capabilities.terminal
                                && tab.session.state != Process::Disconnected
                                && state.pty_available(&tab.session.target)
                                && panes.is_visible_tab(tab.view_id)
                                && !tab.terminal.waiting_to_retry()
                                && !tab.terminal.reading
                                && !tab.terminal.finished
                        })
                        .map(|tab| tab.terminal.poll_interval())
                })
            })
            .min()
    }

    pub(crate) fn message(self, event: Event) -> Message {
        Message::CliWorkbench(Box::new(self.event(event)))
    }

    pub(super) fn clipboard_shortcut(
        self,
        app: &App,
        action: desktop_terminal::message::ContentAction,
    ) -> Option<(iced::widget::Id, Message)> {
        use desktop_terminal::message::{Message as Panel, TerminalMessage};

        let state = self.state(app);
        if state.dialog.is_some() {
            return None;
        }
        let (project_id, project) = state.selected_project()?;
        let tab = project.active_tab()?;
        if !project.panes.is_visible_tab(tab.view_id) {
            return None;
        }
        let widget_id = tab.terminal.view.as_ref()?.widget_id();
        let event = Panel::Terminal(TerminalMessage::ClipboardShortcut(widget_id.clone(), action));
        let message = self.message(Event::Window(
            app.main_window_id?,
            Action::Panel(project_id.to_owned(), project.active_layout, event),
        ));
        Some((widget_id, message))
    }

    pub(super) fn event(self, event: Event) -> Event {
        match self {
            Self::Workbench => event,
            Self::Terminal => Event::Terminal(Box::new(event)),
        }
    }

    fn route_message(self, message: Message) -> Message {
        match message {
            Message::CliWorkbench(event) => match *event {
                Event::Recovery(event) => Message::CliWorkbench(Box::new(Event::Recovery(event))),
                event => self.message(event),
            },
            message => message,
        }
    }

    fn ssh_surface(self) -> SshSessionSurface {
        match self {
            Self::Workbench => SshSessionSurface::Workbench,
            Self::Terminal => SshSessionSurface::Terminal,
        }
    }

    fn includes_session(self, session: &CliWorkbenchSession) -> bool {
        match &session.target {
            CliWorkbenchTarget::Ssh { .. } => session.ssh_surface == Some(self.ssh_surface()),
            CliWorkbenchTarget::ManagedCodex { .. } => self == Self::Workbench,
            CliWorkbenchTarget::Acp { .. } | CliWorkbenchTarget::NativeCli { .. } => true,
            CliWorkbenchTarget::Shell => self != Self::Terminal,
        }
    }
}

pub(crate) fn terminal_panel_visible(app: &App) -> bool {
    app.terminal.is_resource_tab_visible() || terminal_dock_visible(app)
}

pub(crate) fn terminal_dock_visible(app: &App) -> bool {
    super::terminal::dock_visible(app)
        && (app.navigation_tabs.screen != super::Screen::Project
            || app.navigation_panels.show_system_settings
            || app.mobile_layout.mode() == super::state::LayoutMode::Mobile
            || app.terminal.is_fullscreen
            || app.navigation_mode.workspace_mode == super::state::WorkspaceMode::Work
            || super::resource_tabs::active_promoted(app).is_some()
            || !(app.chat_interaction.chat_panel_fullscreen || app.git.git_diff_fullscreen))
}

#[derive(Default)]
pub(crate) struct Workbench {
    collaboration: collaboration::State,
    surface: Surface,
    scope: Option<update::Scope>,
    recovery_round: recovery::State,
    recovery_discovering: bool,
    client: Option<vw_gateway_client::GatewayClient>,
    employee_credential: Option<gateway_shiju_account::ShijuCredential>,
    starting_employee: Option<(String, desktop_session::session::agent::EmployeeTarget)>,
    selected: Option<String>,
    preferred_directory: Option<String>,
    require_preferred_project: bool,
    terminal_directory: Option<String>,
    projects: BTreeMap<String, Project>,
    workspace: workspace::Store,
    legacy_projects: bool,
    legacy_poll_cursor: usize,
    backend: Option<String>,
    native_app: Option<String>,
    native_apps: Vec<CliWorkbenchNativeApp>,
    legacy_native_catalog: bool,
    terminal_available: bool,
    ssh: ssh::State,
    agents: Vec<update::Agent>,
    group_agents_by_project: bool,
    agent_menu: Option<(SessionKey, iced::Point)>,
    sidebar_layout: SidebarLayout,
    dialog: Option<Dialog>,
    error: Option<&'static str>,
    refreshing: bool,
    details_refreshing: bool,
    discovering: bool,
    starting: bool,
    default_shell_pending: bool,
    epoch: u64,
    scope_generation: u64,
    projects_epoch: u64,
    agents_epoch: u64,
    agents_loading: bool,
    agent_launch_epoch: u64,
    launch_preferences: HashMap<crate::app::config::PreferencesScope, LaunchPreferences>,
    pending_launch_preference_save:
        Option<(crate::app::config::PreferencesScope, LaunchPreferences, bool)>,
    pending_preview_goto: Option<(String, usize, usize)>,
}

struct SidebarLayout {
    workspace: pane_grid::State<bool>,
    terminal_pane: pane_grid::Pane,
    sections: pane_grid::State<bool>,
}

impl SidebarLayout {
    const DEFAULT_WIDTH_RATIO: f32 = 0.20;
    const MIN_WIDTH_RATIO: f32 = 0.10;
    const MAX_WIDTH_RATIO: f32 = 0.65;

    fn collapsed(&self) -> bool {
        self.workspace.maximized() == Some(self.terminal_pane)
    }

    fn set_collapsed(&mut self, collapsed: bool) {
        if collapsed {
            self.workspace.maximize(self.terminal_pane);
        } else {
            self.workspace.restore();
        }
    }

    fn resize_width(&mut self, event: pane_grid::ResizeEvent) {
        if event.ratio.is_finite() {
            self.workspace.resize(
                event.split,
                event.ratio.clamp(Self::MIN_WIDTH_RATIO, Self::MAX_WIDTH_RATIO),
            );
        }
    }

    fn resize_sections(&mut self, event: pane_grid::ResizeEvent) {
        if event.ratio.is_finite() {
            self.sections.resize(event.split, event.ratio.clamp(0.23, 0.77));
        }
    }
}

impl Default for SidebarLayout {
    fn default() -> Self {
        let (mut workspace, sidebar) = pane_grid::State::new(false);
        let (terminal_pane, split) = workspace
            .split(pane_grid::Axis::Vertical, sidebar, true)
            .expect("the sidebar pane exists");
        workspace.resize(split, Self::DEFAULT_WIDTH_RATIO);

        let (mut sections, projects) = pane_grid::State::new(false);
        sections
            .split(pane_grid::Axis::Horizontal, projects, true)
            .expect("the projects pane exists");

        Self { workspace, terminal_pane, sections }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SessionKey {
    project: String,
    session: String,
}

struct Project {
    name: String,
    directory: String,
    tabs: BTreeMap<String, Tab>,
    panes: TerminalPanes,
    parked_layouts: BTreeMap<u64, TerminalPanes>,
    layout_order: Vec<u64>,
    selected_gateway_layouts: HashSet<u64>,
    active_layout: u64,
    next_layout: u64,
    layout_names: BTreeMap<u64, String>,
    layout_loaded: bool,
    recovery_pending: bool,
    layout_menu: Option<(u64, iced::Point)>,
    tab_menu: Option<(u64, f32, f32)>,
    content_menu: Option<(u64, iced::Point)>,
    content_menu_link: Option<iced_term::ResolvedLink>,
    disconnected: bool,
    approval_error: bool,
}

struct Tab {
    view_id: u64,
    session: CliWorkbenchSession,
    native_picker: launch_models::Picker,
    name: Option<String>,
    employee_target: Option<desktop_session::session::agent::EmployeeTarget>,
    hidden: bool,
    missing: bool,
    stopping: bool,
    recovery: Option<vw_api_types::cli_workbench::CliWorkbenchRecoverySession>,
    approval: Option<PendingPermissionRequestDto>,
    approving: Option<String>,
    turns: Vec<Turn>,
    conversation: conversation::State,
    reply: text_editor::Content,
    reply_context: composer_context::State,
    action_error: Option<&'static str>,
    terminal: terminal::Attachment,
    drafts: Vec<CliWorkbenchDraft>,
    resolving_draft: Option<String>,
}

struct Turn {
    request: String,
    prompt: Option<String>,
    snapshot: Option<CliWorkbenchMessage>,
    error: Option<&'static str>,
    recover: bool,
    submitting: Option<window::Id>,
    subscribing: bool,
}

enum Dialog {
    Collaboration(collaboration::Key, iced::widget::Id),
    Rename(SessionKey, String),
    RenameLayout(String, u64, String),
    ReadDraft(SessionKey, String),
    LaunchAgent(AgentLaunch),
    Ssh(ssh::Panel),
}

struct AgentLaunch {
    agent_query: String,
    target: CliWorkbenchTarget,
    project: String,
    layout: u64,
    pane: pane_grid::Pane,
    direction: Option<pane_grid::Direction>,
    replace_session: Option<SessionKey>,
    epoch: u64,
    mode: WorkbenchTaskMode,
    mode_edited: bool,
    recovery_targets: Option<Vec<CliWorkbenchTarget>>,
    auto_resume: bool,
    employee: Option<super::digital_employees::chat::Selection>,
    models: Option<Result<Vec<ProviderModelsSummary>, ()>>,
    model_picker: launch_models::Picker,
    native_picker: launch_models::Picker,
    native_key: Option<String>,
    model_edited: bool,
}

impl AgentLaunch {
    const MODEL_PICKER_ID: &'static str = "cli-workbench-launch-model";

    fn catalog(
        models: &Option<Result<Vec<ProviderModelsSummary>, ()>>,
    ) -> launch_models::Catalog<'_> {
        match models {
            Some(Ok(models)) => launch_models::Catalog::Ready(models),
            Some(Err(())) => launch_models::Catalog::Unavailable,
            None => launch_models::Catalog::Loading,
        }
    }

    fn model_context<'a>(
        providers: &'a [ProviderModelsSummary],
        backend: &'a str,
    ) -> launch_models::Context<'a> {
        use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};
        // Launch mode owns the source. The picker uses the backend to filter effort levels.
        const SOURCES: &[AcpModelSourceCapability] =
            &[AcpModelSourceCapability::Supported { source: AcpModelSource::SessionModel }];
        launch_models::Context {
            agent: launch_models::Agent::Acp {
                backend,
                sources: Some(SOURCES),
            },
            catalog: launch_models::Catalog::Ready(providers),
        }
    }

    fn is_current(&self, state: &Workbench) -> bool {
        !state.starting
            && state.selected_project().is_some_and(|(id, project)| {
                id == self.project
                    && !project.disconnected
                    && project.active_layout == self.layout
                    && project.panes.grid.get(self.pane).is_some()
            })
    }

    fn is_employee(&self) -> bool {
        update::employee_target(&self.target)
    }

    fn supports_auto_resume(&self, target: &CliWorkbenchTarget) -> bool {
        !self.is_employee()
            && self.recovery_targets.as_ref().is_some_and(|targets| targets.contains(target))
    }
}

impl Tab {
    fn reopenable_session(&self) -> bool {
        self.missing || (self.session.capabilities.terminal && self.session.state == Process::Exited)
    }

    fn new(session: CliWorkbenchSession) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_VIEW_ID: AtomicU64 = AtomicU64::new(1);
        let mut tab = Self {
            view_id: NEXT_VIEW_ID.fetch_add(1, Ordering::Relaxed),
            native_picker: native::picker(session.acp_native_selection.clone()),
            session,
            name: None,
            employee_target: None,
            hidden: false,
            missing: false,
            stopping: false,
            recovery: None,
            approval: None,
            approving: None,
            turns: Vec::new(),
            conversation: conversation::State::default(),
            reply: text_editor::Content::new(),
            reply_context: composer_context::State::default(),
            action_error: None,
            terminal: terminal::Attachment::default(),
            drafts: Vec::new(),
            resolving_draft: None,
        };
        tab.discover_turns();
        tab
    }

    fn discover_turns(&mut self) {
        for request in &self.session.recent_request_ids {
            if self.turns.iter().any(|turn| &turn.request == request) {
                continue;
            }
            self.turns.push(Turn {
                request: request.clone(),
                prompt: None,
                snapshot: None,
                error: None,
                recover: true,
                submitting: None,
                subscribing: false,
            });
        }
    }

    fn is_agent(&self) -> bool {
        matches!(
            self.session.target,
            CliWorkbenchTarget::Acp { .. }
                | CliWorkbenchTarget::NativeCli { .. }
                | CliWorkbenchTarget::ManagedCodex { .. }
        )
    }

    fn discard_when_hidden(&self, recovery_pending: bool) -> bool {
        self.missing
            && self.recovery.is_none()
            && !recovery_pending
            && !matches!(
                &self.session.target,
                CliWorkbenchTarget::NativeCli { app_id } if recoverable_native_app(app_id)
            )
            && !matches!(&self.session.target, CliWorkbenchTarget::ManagedCodex { .. })
    }

    fn can_send(&self) -> bool {
        !self.native_picker.native_pending() && !self.stopping
            && match self.session.capabilities.delivery {
                CliWorkbenchDeliveryCapability::Structured => {
                    self.session.state == Process::Ready
                        && self.turns.iter().all(|turn| turn.prompt.is_none() || !turn.recover)
                }
                CliWorkbenchDeliveryCapability::Draft => self.session.state == Process::Running,
                CliWorkbenchDeliveryCapability::Unavailable => false,
            }
    }

    fn reply_pending(&self) -> bool {
        self.turns.iter().any(|turn| turn.submitting.is_some())
    }

    fn can_edit_reply(&self) -> bool {
        !self.missing
            && !self.stopping
            && !self.reply_pending()
            && matches!(
                self.session.state,
                Process::Ready | Process::Running | Process::WaitingForApproval
            )
    }

    fn reply_text(&self) -> Option<String> {
        let text = self.reply_context.message_text(&self.reply);
        (!text.is_empty() && text.len() <= vw_api_types::cli_workbench::MAX_WORKBENCH_MESSAGE_BYTES)
            .then_some(text)
    }

    fn can_stop(&self) -> bool {
        !self.stopping
            && !matches!(
                self.session.state,
                Process::Stopping | Process::Exited | Process::Disconnected
            )
    }

    fn begin_stop(&mut self) -> bool {
        if !self.can_stop() {
            return false;
        }
        self.stopping = true;
        self.action_error = None;
        true
    }

    fn finish_stop(&mut self, result: Result<CliWorkbenchSession, CliWorkbenchError>) {
        self.stopping = false;
        match result {
            Ok(session)
                if session.id == self.session.id
                    && session.project_id == self.session.project_id =>
            {
                self.session = session;
                self.approval = None;
                if let Some(recovery) = &mut self.recovery {
                    recovery.status =
                        vw_api_types::cli_workbench::CliWorkbenchRecoveryStatus::Stopped;
                    recovery.auto_resume = false;
                    recovery.reason = None;
                    recovery.previous_turn_interrupted = false;
                }
            }
            Ok(_) => self.action_error = Some("网关返回无效的工作台会话"),
            Err(error) => self.action_error = Some(update::error_label(error.code)),
        }
    }
}

impl Project {
    fn new(name: String, directory: String) -> Self {
        Self {
            name,
            directory,
            tabs: BTreeMap::new(),
            panes: Default::default(),
            parked_layouts: BTreeMap::new(),
            layout_order: vec![1],
            selected_gateway_layouts: HashSet::new(),
            active_layout: 1,
            next_layout: 2,
            layout_names: BTreeMap::new(),
            layout_loaded: false,
            recovery_pending: false,
            layout_menu: None,
            tab_menu: None,
            content_menu: None,
            content_menu_link: None,
            disconnected: false,
            approval_error: false,
        }
    }

    fn tab_for_view(&self, view_id: u64) -> Option<&Tab> {
        self.tabs.values().find(|tab| tab.view_id == view_id)
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.layout_active_tab(self.active_layout)
    }

    fn layout_panes(&self, layout: u64) -> Option<&TerminalPanes> {
        if self.active_layout == layout {
            Some(&self.panes)
        } else {
            self.parked_layouts.get(&layout)
        }
    }

    fn layout_active_tab(&self, layout: u64) -> Option<&Tab> {
        let panes = self.layout_panes(layout)?;
        self.tab_for_view(panes.grid.get(panes.focused)?.active_id?)
    }

    fn layout_tabs(&self) -> impl Iterator<Item = &Tab> + '_ {
        self.panes
            .grid
            .iter()
            .flat_map(|(_, pane)| pane.tabs.iter())
            .filter_map(|&id| self.tab_for_view(id))
    }

    fn layout_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.layout_order.iter().copied()
    }

    fn ensure_parked_layout(&mut self, id: u64) {
        if id != self.active_layout {
            self.parked_layouts.entry(id).or_insert_with(|| {
                self.layout_order.push(id);
                TerminalPanes::default()
            });
        }
    }

    fn new_layout(&mut self) -> bool {
        let id = self.next_layout;
        let Some(next) = id.checked_add(1) else { return false };
        self.next_layout = next;
        self.ensure_parked_layout(id);
        self.select_layout(id)
    }

    fn duplicate_layout_slot(&mut self, source_id: u64) -> Option<u64> {
        if self.active_layout != source_id && !self.parked_layouts.contains_key(&source_id) {
            return None;
        }
        let id = self.next_layout;
        let next = id.checked_add(1)?;
        self.next_layout = next;
        self.parked_layouts.insert(id, TerminalPanes::default());
        if let Some(pos) = self.layout_order.iter().position(|&layout| layout == source_id) {
            self.layout_order.insert(pos + 1, id);
        } else {
            self.layout_order.push(id);
        }
        if let Some(name) = self.layout_names.get(&source_id).cloned() {
            self.layout_names.insert(id, name);
        }
        self.select_layout(id);
        Some(id)
    }

    fn move_layout(&mut self, source: u64, target: u64) -> bool {
        self.layout_menu = None;
        group_order::move_to(&mut self.layout_order, source, target, |_| true)
    }

    fn select_layout(&mut self, id: u64) -> bool {
        self.layout_menu = None;
        if self.active_layout == id {
            return true;
        }
        let Some(next) = self.parked_layouts.remove(&id) else { return false };
        self.panes.split_menu = None;
        let old = std::mem::replace(&mut self.panes, next);
        self.parked_layouts.insert(self.active_layout, old);
        self.active_layout = id;
        self.tab_menu = None;
        self.content_menu = None;
        self.content_menu_link = None;
        true
    }

    fn close_layout(&mut self, id: u64) -> bool {
        self.layout_menu = None;
        if id == self.active_layout {
            let Some(next) = group_order::after_close(self.layout_ids(), id) else { return false };
            self.select_layout(next);
        }
        let Some(closed) = self.parked_layouts.remove(&id) else { return false };
        self.layout_order.retain(|&layout| layout != id);
        self.selected_gateway_layouts.remove(&id);
        self.layout_names.remove(&id);
        let view_ids: HashSet<_> =
            closed.grid.iter().flat_map(|(_, pane)| pane.tabs.iter().copied()).collect();
        for tab in self.tabs.values_mut() {
            if view_ids.contains(&tab.view_id) {
                tab.hidden = true;
            }
        }
        true
    }

    fn close_layouts(&mut self, anchor: u64, scope: TabCloseScope) -> bool {
        self.layout_menu = None;
        let layouts: Vec<_> = self.layout_ids().collect();
        let targets = scope.targets(&layouts, anchor);
        if targets.is_empty() || (matches!(scope, TabCloseScope::All) && !self.new_layout()) {
            return false;
        }
        let active = self.active_layout;
        for &id in targets.iter().filter(|&&id| id != active) {
            self.close_layout(id);
        }
        if targets.contains(&active) {
            self.close_layout(active);
        }
        true
    }

    fn layout_with_tab(&self, tab: u64) -> Option<u64> {
        let contains =
            |panes: &TerminalPanes| panes.grid.iter().any(|(_, pane)| pane.tabs.contains(&tab));
        if contains(&self.panes) {
            return Some(self.active_layout);
        }
        self.parked_layouts.iter().find_map(|(&id, panes)| contains(panes).then_some(id))
    }

    fn layout_mut(&mut self, id: u64) -> Option<&mut TerminalPanes> {
        if self.active_layout == id {
            Some(&mut self.panes)
        } else {
            self.parked_layouts.get_mut(&id)
        }
    }

    fn select(&mut self, id: &str) {
        let Some(tab) = self.tabs.get_mut(id) else { return };
        tab.hidden = false;
        tab.terminal.suppress_initial_focus = false;
        let view_id = tab.view_id;
        if let Some(layout) = self.layout_with_tab(view_id) {
            self.select_layout(layout);
            self.panes.select(view_id);
        } else {
            self.panes.add(self.panes.focused, view_id);
        }
    }

    fn discard_missing_detached_tabs(&mut self) {
        let pending = self.recovery_pending;
        self.tabs.retain(|_, tab| !tab.hidden || !tab.discard_when_hidden(pending));
    }

    fn hide(&mut self, id: &str) {
        let Some(tab) = self.tabs.get_mut(id) else { return };
        tab.hidden = true;
        if self.tab_menu.is_some_and(|(view_id, ..)| view_id == tab.view_id) {
            self.tab_menu = None;
        }
        if self.content_menu.is_some_and(|(view_id, _)| view_id == tab.view_id) {
            self.content_menu = None;
            self.content_menu_link = None;
        }
        let view_id = tab.view_id;
        if let Some(layout) = self.layout_with_tab(view_id).and_then(|id| self.layout_mut(id)) {
            layout.remove(view_id);
        }
    }

    fn replace_missing_tab(&mut self, id: &str, session: CliWorkbenchSession) -> bool {
        let Some(old) = self.tabs.get(id).filter(|tab| tab.reopenable_session() && !tab.hidden)
        else {
            return false;
        };
        let mut tab = Tab::new(session);
        tab.view_id = old.view_id;
        tab.name.clone_from(&old.name);
        tab.employee_target.clone_from(&old.employee_target);
        tab.terminal.fresh = tab.session.capabilities.terminal;
        let session_id = tab.session.id.clone();
        if session_id != id {
            self.hide(&session_id);
        }
        self.tabs.remove(id);
        self.tabs.insert(session_id, tab);
        true
    }

    fn place_started(
        &mut self,
        session: CliWorkbenchSession,
        layout: u64,
        pane: iced::widget::pane_grid::Pane,
        direction: Option<iced::widget::pane_grid::Direction>,
    ) -> bool {
        let session_id = session.id.clone();
        let view_id =
            self.tabs.entry(session_id.clone()).or_insert_with(|| Tab::new(session)).view_id;
        if self.active_layout != layout && !self.parked_layouts.contains_key(&layout) {
            self.hide(&session_id);
            return false;
        }
        if let Some(owner) = self.layout_with_tab(view_id)
            && owner != layout
            && let Some(panes) = self.layout_mut(owner)
        {
            panes.remove(view_id);
        }
        let Some(tab) = self.tabs.get_mut(&session_id) else { return false };
        let terminal = tab.session.capabilities.terminal;
        if terminal && tab.terminal.view.is_none() {
            tab.terminal.fresh = true;
            tab.terminal.suppress_initial_focus = false;
        }
        tab.hidden = false;
        let visible = self.active_layout == layout;
        let Some(panes) = self.layout_mut(layout) else { return false };
        let pane = if panes.grid.get(pane).is_some() { pane } else { panes.focused };
        let destination = direction
            .and_then(|direction| {
                let has_other_tab = panes.grid.get(pane)?.tabs.iter().any(|id| *id != view_id);
                if !has_other_tab {
                    return None;
                }
                panes.grid.restore();
                panes.split(pane, direction)
            })
            .unwrap_or(pane);
        panes.place(destination, view_id);
        terminal && visible
    }

    fn place_duplicated_tab(
        &mut self,
        session: CliWorkbenchSession,
        layout: u64,
        pane: iced::widget::pane_grid::Pane,
        after_view_id: u64,
    ) -> bool {
        let session_id = session.id.clone();
        let view_id =
            self.tabs.entry(session_id.clone()).or_insert_with(|| Tab::new(session)).view_id;
        if self.active_layout != layout && !self.parked_layouts.contains_key(&layout) {
            self.hide(&session_id);
            return false;
        }
        if let Some(owner) = self.layout_with_tab(view_id)
            && owner != layout
            && let Some(panes) = self.layout_mut(owner)
        {
            panes.remove(view_id);
        }
        let Some(tab) = self.tabs.get_mut(&session_id) else { return false };
        let terminal = tab.session.capabilities.terminal;
        if terminal && tab.terminal.view.is_none() {
            tab.terminal.fresh = true;
            tab.terminal.suppress_initial_focus = false;
        }
        tab.hidden = false;
        let visible = self.active_layout == layout;
        let Some(panes) = self.layout_mut(layout) else { return false };
        if !panes.insert_after(after_view_id, view_id) {
            let destination = if panes.grid.get(pane).is_some() { pane } else { panes.focused };
            panes.place(destination, view_id);
        }
        terminal && visible
    }

    fn merge_sessions(&mut self, sessions: Vec<CliWorkbenchSession>) -> bool {
        let mut changed = false;
        let confirmed: HashSet<_> = sessions.iter().map(|session| session.id.as_str()).collect();
        for (id, tab) in &mut self.tabs {
            if !confirmed.contains(id.as_str()) {
                let previous = tab.session.state;
                if tab.recovery.as_ref().is_some_and(|record| {
                    record.status
                        == vw_api_types::cli_workbench::CliWorkbenchRecoveryStatus::Stopped
                }) {
                    tab.session.state = Process::Exited;
                } else if tab.session.state != Process::Exited {
                    tab.session.state = Process::Disconnected;
                }
                changed |= !tab.missing || previous != tab.session.state || tab.approval.is_some();
                tab.approval = None;
                tab.missing = true;
            }
        }
        for mut session in sessions {
            let id = session.id.clone();
            let recoverable_native =
                matches!(
                    &session.target,
                    CliWorkbenchTarget::NativeCli { app_id } if recoverable_native_app(app_id)
                ) || matches!(&session.target, CliWorkbenchTarget::ManagedCodex { .. });
            if let Some(tab) = self.tabs.get_mut(&id) {
                if tab.recovery.as_ref().is_some_and(|record| {
                    record.status
                        == vw_api_types::cli_workbench::CliWorkbenchRecoveryStatus::Stopped
                }) && !matches!(session.state, Process::Exited | Process::Stopping)
                {
                    continue;
                }
                if session.capabilities.terminal
                    && session.state == Process::Running
                    && (tab.missing
                        || matches!(tab.session.state, Process::Exited | Process::Disconnected))
                {
                    if !tab.missing
                        && tab.session.state == Process::Disconnected
                        && tab.terminal.view.is_some()
                    {
                        tab.terminal.finished = false;
                        tab.terminal.retry_now();
                        if matches!(tab.terminal.error, Some("终端连接已断开")) {
                            tab.terminal.error = None;
                        }
                    } else {
                        tab.terminal = if tab.terminal.view.is_some() {
                            terminal::Attachment::default()
                        } else {
                            terminal::Attachment::recovered()
                        };
                    }
                }
                if tab.session.state == Process::Exited && session.state == Process::Disconnected {
                    session.state = Process::Exited;
                }
                if !tab.native_picker.native_pending()
                    && (tab.session.acp_native_selection != session.acp_native_selection
                        || tab.missing || tab.session.state != session.state
                        || tab.session.recent_request_ids != session.recent_request_ids)
                {
                    tab.native_picker = native::picker(session.acp_native_selection.clone());
                }
                changed |= tab.missing || tab.session != session;
                tab.session = session;
                tab.missing = false;
                tab.discover_turns();
                if tab.session.state != Process::WaitingForApproval {
                    changed |= tab.approval.is_some();
                    tab.approval = None;
                }
            } else if session.capabilities.available {
                changed = true;
                let mut tab = Tab::new(session);
                tab.terminal.suppress_initial_focus = recoverable_native;
                let view_id = tab.view_id;
                self.tabs.insert(id, tab);
                self.add_discovered_tab(view_id);
            }
        }
        changed
    }

    fn add_discovered_tab(&mut self, tab: u64) {
        let first_layout = self.layout_ids().next().expect("project has an active layout");
        let panes = self.layout_mut(first_layout).expect("first layout exists");
        let focused = panes.focused;
        let active = panes.grid.get(focused).and_then(|pane| pane.active_id);
        panes.add(focused, tab);
        if let Some(active) = active {
            panes.select(active);
        }
    }
}

impl Workbench {
    pub(super) fn employee_launch(
        &self,
    ) -> Option<(u64, Option<&desktop_session::session::agent::EmployeeTarget>)> {
        let Dialog::LaunchAgent(dialog) = self.dialog.as_ref()? else { return None };
        (dialog.is_employee() && dialog.is_current(self) && update::current_scope(self))
            .then(|| (dialog.epoch, dialog.employee.as_ref().map(|selection| &selection.target)))
    }

    pub(super) fn select_employee(
        &mut self,
        epoch: u64,
        selection: super::digital_employees::chat::Selection,
        credential: gateway_shiju_account::ShijuCredential,
    ) {
        if self.employee_launch().is_some_and(|(current, _)| current == epoch)
            && let Some(Dialog::LaunchAgent(dialog)) = &mut self.dialog
        {
            self.employee_credential = Some(credential);
            dialog.employee = Some(selection);
        }
    }

    pub(super) fn invalidate_employees(&mut self) {
        self.collaboration = Default::default();
        if matches!(self.dialog, Some(Dialog::Collaboration(..))) {
            self.dialog = None;
        }
        if matches!(&self.dialog, Some(Dialog::LaunchAgent(dialog)) if dialog.is_employee()) {
            self.dialog = None;
        }
        if self.employee_credential.take().is_none() {
            return;
        }
        self.starting_employee = None;
        for project in self.projects.values_mut() {
            let ids: Vec<_> = project
                .tabs
                .iter()
                .filter(|(_, tab)| update::employee_target(&tab.session.target))
                .map(|(id, _)| id.clone())
                .collect();
            for id in ids {
                project.hide(&id);
                project.tabs.remove(&id);
            }
        }
        self.epoch += 1;
    }

    pub(super) fn project_names(&self) -> impl Iterator<Item = (&str, &str)> {
        self.projects.values().map(|project| (project.directory.as_str(), project.name.as_str()))
    }

    pub(super) fn switcher_project_directory(&self) -> Option<&str> {
        if self.dialog.is_some() || !update::current_scope(self) {
            return None;
        }
        self.selected_project().map(|(_, project)| project.directory.as_str())
    }

    pub(super) fn has_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    pub(crate) fn terminal_ssh() -> Self {
        Self { surface: Surface::Terminal, ..Self::default() }
    }

    pub(crate) fn terminal_ssh_visible(&self, directory: Option<&str>, group: u64) -> bool {
        self.terminal_ssh_project(directory, group).is_some_and(|(_, project)| {
            project.selected_gateway_layouts.contains(&group)
                && project.layout_active_tab(group).is_some()
        })
    }

    pub(super) fn focus_terminal_ssh(&self) -> Task<Message> {
        terminal::focus(self)
    }

    fn terminal_ssh_project(
        &self,
        directory: Option<&str>,
        group: u64,
    ) -> Option<(&str, &Project)> {
        let (id, project) = self.selected_project()?;
        (directory.is_some()
            && self.terminal_directory.as_deref() == directory
            && Some(project.directory.as_str()) == directory
            && project.layout_panes(group).is_some())
        .then_some((id, project))
    }

    pub(super) fn terminal_project_changed(&self, directory: Option<&str>) -> bool {
        self.terminal_directory.as_deref() != directory
    }

    pub(crate) fn terminal_needs_refresh(&self, directory: Option<&str>) -> bool {
        directory.is_some()
            && (self.terminal_project_changed(directory)
                || matches!(self.error, Some("无法读取工作台项目" | "工作台与网关断开连接"),)
                || self.dialog.is_some()
                || self
                    .selected_project()
                    .is_some_and(|(_, project)| project.tabs.values().any(|tab| !tab.hidden)))
    }

    pub(crate) fn sync_terminal_group(
        &mut self,
        directory: Option<&str>,
        terminal: &super::TerminalState,
        closed: impl IntoIterator<Item = u64>,
    ) {
        let Some(directory) = directory else { return };
        if self.terminal_directory.as_deref() != Some(directory) {
            return;
        }
        let project = match self.selected.as_deref() {
            Some(id) => self.projects.get_mut(id),
            None => self.projects.values_mut().find(|project| project.directory == directory),
        };
        let Some(project) = project else {
            return;
        };
        let mut closed = closed
            .into_iter()
            .filter(|id| terminal.groups().all(|(group, _)| group != *id))
            .peekable();
        let group = terminal.active_group();
        if matches!(&self.dialog, Some(Dialog::Collaboration(key, _)) if key.layout != group) {
            self.dialog = None;
        }
        if project.active_layout != group {
            if project.active_layout == 1
                && project.parked_layouts.is_empty()
                && closed.peek().is_none()
                && terminal.groups().all(|(id, _)| id != 1)
            {
                if project.selected_gateway_layouts.remove(&1) {
                    project.selected_gateway_layouts.insert(group);
                }
                project.active_layout = group;
                project.layout_order = vec![group];
            } else {
                project.ensure_parked_layout(group);
                project.select_layout(group);
            }
        }
        for id in [terminal.dock_group, terminal.resource_group()].into_iter().flatten() {
            if id != group && terminal.group_panes(id).is_some() {
                project.ensure_parked_layout(id);
            }
        }
        let mut changed = false;
        for id in closed {
            changed |= project.close_layout(id);
        }
        if changed {
            project.discard_missing_detached_tabs();
            self.checkpoint_layout();
        }
    }

    pub(crate) fn duplicate_synced_terminal_group(
        &mut self,
        window: Option<window::Id>,
        directory: Option<&str>,
        source_group: u64,
        new_group: u64,
        visible: bool,
    ) -> Task<Message> {
        let Some(id) = window else { return Task::none() };
        let Some((project_id, project)) = self.terminal_ssh_project(directory, new_group) else {
            return Task::none();
        };
        let project_id = project_id.to_owned();
        let select_gateway = project.selected_gateway_layouts.contains(&source_group);
        update::duplicate_existing_layout(
            self,
            id,
            &project_id,
            source_group,
            new_group,
            select_gateway,
            visible,
        )
        .map(|message| Surface::Terminal.route_message(message))
    }

    fn selected_project(&self) -> Option<(&str, &Project)> {
        let id = self.selected.as_deref()?;
        Some((id, self.projects.get(id)?))
    }

    pub(crate) fn has_working_agent(&self) -> bool {
        self.projects.values().any(|project| {
            project.tabs.values().any(|tab| {
                view::AgentStatus::for_tab(project, tab) == Some(view::AgentStatus::Working)
            })
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn has_visible_agent(&self) -> bool {
        self.projects.values().any(|project| {
            project.tabs.values().any(|tab| view::AgentStatus::for_tab(project, tab).is_some())
        })
    }

    pub(crate) fn restore_sidebar_preference(&mut self, cfg: &serde_json::Value) {
        if let Some(collapsed) =
            cfg.get(WORKBENCH_SIDEBAR_COLLAPSED).and_then(|value| value.as_bool())
        {
            self.sidebar_layout.set_collapsed(collapsed);
        }
    }

    pub(crate) fn set_launch_preferences(
        &mut self,
        scope: crate::app::config::PreferencesScope,
        preferences: LaunchPreferences,
    ) {
        self.launch_preferences.insert(scope, preferences);
    }

    fn preference_scope(&self) -> crate::app::config::PreferencesScope {
        let endpoint = self
            .scope
            .as_ref()
            .map(|scope| scope.0.clone())
            .unwrap_or_else(super::config::gateway_client_endpoint);
        super::config::preferences_scope(&endpoint)
    }

    pub(super) fn preferred_launch_mode(
        &self,
        target: &CliWorkbenchTarget,
        available_modes: &[WorkbenchTaskMode],
    ) -> Option<WorkbenchTaskMode> {
        let scope = self.preference_scope();
        self.launch_preferences
            .get(&scope)
            .and_then(|prefs| prefs.preferred_mode(&self.agents, target, available_modes))
    }

    pub(super) fn preferred_client_model(
        &self,
        target: &CliWorkbenchTarget,
    ) -> Option<launch_preferences::ClientModelPreference> {
        let scope = self.preference_scope();
        self.launch_preferences
            .get(&scope)
            .and_then(|prefs| prefs.preferred_client_model(&self.agents, target))
    }

    pub(super) fn record_launch_preference(
        &mut self,
        target: &CliWorkbenchTarget,
        update_mode: Option<WorkbenchTaskMode>,
        client_model: Option<launch_preferences::ClientModelPreference>,
        native: Option<(String, Option<vw_api_types::cli_workbench::AcpNativeSelection>)>,
    ) {
        let scope = self.preference_scope();
        let prefs = self.launch_preferences.entry(scope.clone()).or_default();
        let native_changed = match native {
            Some((key, Some(selection))) => prefs.native.insert(key, selection.clone()) != Some(selection),
            Some((key, None)) => prefs.native.remove(&key).is_some(),
            None => false,
        };
        let changed = prefs.record_launch(
            &self.agents,
            target,
            update_mode,
            client_model,
        );
        if changed || native_changed {
            let prefs = self.launch_preferences[&scope].clone();
            let persist_remote = self.scope.as_ref().is_some_and(|bound| {
                bound == &update::Scope(super::config::gateway_client_endpoint())
                    && self
                        .client
                        .as_ref()
                        .is_some_and(|client| &update::Scope(client.endpoint().clone()) == bound)
            });
            self.pending_launch_preference_save = Some((scope, prefs, persist_remote));
        }
    }

    fn pty_available(&self, target: &CliWorkbenchTarget) -> bool {
        if matches!(target, CliWorkbenchTarget::Ssh { .. }) {
            self.ssh.catalog.is_some()
        } else {
            self.terminal_available
        }
    }

    fn tab_mut(&mut self, key: &SessionKey) -> Option<&mut Tab> {
        self.projects.get_mut(&key.project)?.tabs.get_mut(&key.session)
    }

    fn visible_agent(&self, key: &SessionKey) -> Option<&Tab> {
        let project = self.projects.get(&key.project)?;
        let tab = project.tabs.get(&key.session)?;
        view::AgentStatus::for_tab(project, tab).map(|_| tab)
    }

    fn disconnected_agent(&self, key: &SessionKey) -> Option<&Tab> {
        let project = self.projects.get(&key.project)?;
        let tab = project.tabs.get(&key.session)?;
        (view::AgentStatus::for_tab(project, tab) == Some(view::AgentStatus::Disconnected))
            .then_some(tab)
    }

    fn disconnected_agents(&self) -> impl Iterator<Item = SessionKey> + '_ {
        self.projects.iter().flat_map(|(project_id, project)| {
            project.tabs.values().filter_map(move |tab| {
                (view::AgentStatus::for_tab(project, tab) == Some(view::AgentStatus::Disconnected))
                    .then(|| SessionKey {
                        project: project_id.clone(),
                        session: tab.session.id.clone(),
                    })
            })
        })
    }

    pub(super) fn close_agent_menu(&mut self) {
        self.agent_menu = None;
    }

    fn close_stale_agent_menu(&mut self) {
        if self.dialog.is_some()
            || self.agent_menu.as_ref().is_some_and(|(key, _)| self.visible_agent(key).is_none())
        {
            self.close_agent_menu();
        }
    }

    fn locate(&mut self, key: &SessionKey) -> bool {
        let Some(project) = self.projects.get_mut(&key.project) else { return false };
        if !project.tabs.contains_key(&key.session) {
            return false;
        }
        self.selected = Some(key.project.clone());
        project.select(&key.session);
        true
    }

    fn apply_turn(
        &mut self,
        key: &SessionKey,
        request: &str,
        result: Result<CliWorkbenchMessage, CliWorkbenchError>,
        submitted: bool,
    ) -> bool {
        let Some(tab) = self.tab_mut(key) else { return false };
        let Some(index) = tab.turns.iter().position(|turn| turn.request == request) else {
            return false;
        };
        let latest = index + 1 == tab.turns.len();
        let turn = &mut tab.turns[index];
        if submitted {
            turn.submitting = None;
        }
        match result {
            Ok(snapshot)
                if snapshot.id.target_session_id == key.session
                    && snapshot.id.request_id == request
                    && turn
                        .snapshot
                        .as_ref()
                        .is_none_or(|old| snapshot.revision >= old.revision) =>
            {
                let refresh_status = latest
                    && !tab.hidden
                    && !tab.missing
                    && !tab.stopping
                    && matches!(tab.session.target, CliWorkbenchTarget::Acp { .. })
                    && turn.snapshot.as_ref().is_none_or(|old| old.state != snapshot.state)
                    && match snapshot.state {
                        CliWorkbenchMessageState::Accepted
                        | CliWorkbenchMessageState::Submitted => {
                            matches!(
                                tab.session.state,
                                Process::Ready | Process::WaitingForApproval
                            )
                        }
                        CliWorkbenchMessageState::WaitingForApproval => {
                            matches!(tab.session.state, Process::Ready | Process::Running)
                        }
                        CliWorkbenchMessageState::Completed | CliWorkbenchMessageState::Failed => {
                            matches!(
                                tab.session.state,
                                Process::Running | Process::WaitingForApproval
                            )
                        }
                        CliWorkbenchMessageState::PendingSubmission => false,
                    };
                turn.recover = !snapshot.is_settled();
                turn.error = None;
                if turn.snapshot.is_none()
                    && turn
                        .prompt
                        .as_ref()
                        .is_some_and(|prompt| *prompt == tab.reply_context.message_text(&tab.reply))
                {
                    tab.reply = text_editor::Content::new();
                    tab.reply_context.clear_draft();
                }
                turn.snapshot = Some(snapshot);
                return refresh_status;
            }
            Ok(_) => {}
            Err(error) => {
                use vw_api_types::cli_workbench::CliWorkbenchErrorCode as Code;
                turn.error = Some(update::session_error_label(&tab.session.target, error.code));
                turn.recover = if submitted {
                    matches!(error.code, Code::Disconnected | Code::GatewayFailure)
                } else {
                    !matches!(error.code, Code::NotFound | Code::Closed)
                };
            }
        }
        false
    }
}

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    update::update(app, event)
}

pub(super) fn refresh_projects(app: &mut App) -> Task<Message> {
    let Some(id) = app.main_window_id else { return Task::none() };
    if !terminal_panel_visible(app) {
        app.terminal_ssh.terminal_directory = None;
    }
    let mut tasks = Vec::new();
    for surface in [Surface::Workbench, Surface::Terminal] {
        if surface.visible(app) {
            tasks.push(update(app, surface.event(Event::Window(id, Action::Refresh))));
        }
    }
    Task::batch(tasks)
}

pub(super) fn remove_project(app: &mut App, directory: &str) {
    for state in [&mut app.cli_workbench, &mut app.terminal_ssh] {
        if !update::current_scope(state) {
            continue;
        }
        state.checkpoint_layout();
        state.projects.retain(|_, project| project.directory != directory);
        state.close_stale_agent_menu();
        if state.preferred_directory.as_deref() == Some(directory) {
            state.preferred_directory = None;
            state.require_preferred_project = false;
        }
        if state.selected.as_ref().is_some_and(|id| !state.projects.contains_key(id)) {
            state.selected = None;
            state.default_shell_pending = false;
            state.dialog = None;
        }
    }
}

#[cfg(test)]
#[path = "cli_workbench_tests.rs"]
pub(super) mod tests;

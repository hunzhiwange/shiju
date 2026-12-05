//! Subagent conversations scoped to the active parent session.

use std::{collections::HashMap, fmt, sync::Arc, time::Duration};

use desktop_workspace::views::project::layout::subagents::{Action, Entry, Status};
use iced::Task;
use session_ui_types::{ChatMessage, ChatRole};
use vw_gateway_client::{GatewaySubagentStatus, GatewaySubagentSummary};
use web_time::Instant;

use crate::app::message::ViewMessage;
use crate::app::state::{LayoutMode, WorkResourceMode, WorkspaceMode};
use crate::app::{App, Message, Screen};

mod composer;
mod history;
mod pane;
mod tools;
use history::Transcript;
pub(crate) use pane::{overview, view};

#[derive(Clone)]
pub enum Event {
    OpenRoster,
    Open(String),
    Back,
    Close,
    Refresh,
    Tick,
    RosterLoaded(u64, Option<Vec<GatewaySubagentSummary>>),
    DetailLoaded(u64, Option<GatewaySubagentSummary>),
    HistoryLoaded(u64, Option<Arc<Transcript>>),
    Transcript(iced::widget::Id, history::Action),
    Composer(iced::widget::Id, composer::Action),
    ComposerFinished(u64, String, bool),
}

impl fmt::Debug for Event {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::OpenRoster => "OpenRoster",
            Self::Open(_) => "Open",
            Self::Back => "Back",
            Self::Close => "Close",
            Self::Refresh => "Refresh",
            Self::Tick => "Tick",
            Self::RosterLoaded(..) => "RosterLoaded",
            Self::DetailLoaded(..) => "DetailLoaded",
            Self::HistoryLoaded(..) => "HistoryLoaded",
            Self::Transcript(..) => "Transcript",
            Self::Composer(..) => "Composer",
            Self::ComposerFinished(..) => "ComposerFinished",
        })
    }
}

#[derive(Default)]
pub(crate) struct State {
    scope: Option<Scope>,
    roster: Load<Vec<GatewaySubagentSummary>>,
    last_roster_request: Option<Instant>,
    selected: Option<Detail>,
    composers: HashMap<String, composer::State>,
    separate_visible: bool,
    request_id: u64,
}

struct Scope {
    parent: String,
    project: Option<String>,
    directory: Option<String>,
    gateway_generation: u64,
}

impl Scope {
    fn matches(&self, app: &App) -> bool {
        app.session_state.active_session_id.as_deref() == Some(self.parent.as_str())
            && app.navigation_tabs.project_path == self.project
            && app.session_state.gateway_user_generation == self.gateway_generation
    }
}

struct Load<T> {
    value: Option<T>,
    pending: Option<u64>,
    failed: bool,
}

impl<T> Default for Load<T> {
    fn default() -> Self {
        Self { value: None, pending: None, failed: false }
    }
}

impl<T> Load<T> {
    fn finish(&mut self, request: u64, value: Option<T>) {
        if self.pending != Some(request) {
            return;
        }
        self.pending = None;
        self.failed = value.is_none();
        if value.is_some() {
            self.value = value;
        }
    }
}

struct Detail {
    id: String,
    summary: Load<GatewaySubagentSummary>,
    history: Load<Arc<Transcript>>,
    requested_history: Option<(Status, u64, Option<u64>)>,
    scroll: iced::widget::Id,
    follow_latest: bool,
    interaction: history::Interaction,
}

impl State {
    pub(crate) fn clear(&mut self) {
        let request_id = self.request_id;
        *self = Self { request_id, ..Self::default() };
    }

    fn next_request(&mut self) -> u64 {
        self.request_id = self.request_id.wrapping_add(1);
        self.request_id
    }

    fn is_current(&self, app: &App) -> bool {
        self.scope.as_ref().is_some_and(|scope| scope.matches(app))
    }

    pub(crate) fn close_separate(&mut self) {
        if self.separate_visible {
            self.separate_visible = false;
            self.selected = None;
        }
    }
}

pub(crate) fn message(event: Event) -> Message {
    Message::View(ViewMessage::Subagents(event))
}

fn action_message(action: Action) -> Message {
    message(match action {
        Action::Open(id) => Event::Open(id),
        Action::Back => Event::Back,
    })
}

pub(crate) fn separate_visible(app: &App) -> bool {
    app.subagents.separate_visible && app.subagents.is_current(app)
}

pub(crate) fn has_subagents(app: &App) -> bool {
    app.subagents.is_current(app)
        && app.subagents.roster.value.as_ref().is_some_and(|rows| !rows.is_empty())
}

pub(crate) fn has_panel(app: &App, selected: bool) -> bool {
    has_subagents(app)
        || (selected
            && app.subagents.is_current(app)
            && (app.subagents.selected.is_some()
                || (app.subagents.roster.value.is_none()
                    && (app.subagents.roster.pending.is_some() || app.subagents.roster.failed))))
}

pub(crate) fn selected_text(app: &App) -> Option<&str> {
    if !detail_visible(app) || !app.subagents.is_current(app) {
        return None;
    }
    app.subagents.selected.as_ref()?.interaction.selected_text()
}

fn project_visible(app: &App) -> bool {
    app.navigation_tabs.screen == Screen::Project
        && !app.navigation_panels.show_system_settings
        && !app.terminal.is_fullscreen
        && (app.mobile_layout.mode() == LayoutMode::Desktop
            || (!app.mobile_layout.drawer_open && !app.mobile_layout.mine_open))
}

fn work_panel(app: &App) -> bool {
    app.mobile_layout.mode() == LayoutMode::Desktop
        && app.navigation_mode.workspace_mode == WorkspaceMode::Work
}

pub(crate) fn should_poll(app: &App) -> bool {
    project_visible(app)
        && app.session_state.active_session_id.is_some()
        && (app.mobile_layout.mode() == LayoutMode::Desktop || separate_visible(app))
}

pub(crate) fn refresh_visible(app: &mut App) -> Task<Message> {
    if should_poll(app) { refresh(app, true) } else { Task::none() }
}

fn detail_visible(app: &App) -> bool {
    should_poll(app)
        && if app.mobile_layout.mode() != LayoutMode::Desktop {
            separate_visible(app)
        } else {
            crate::app::views::project::work_resources::tab_visible(app, WorkResourceMode::Subagents)
        }
}

fn bind_scope(app: &mut App) -> bool {
    if app.subagents.is_current(app) {
        return true;
    }
    app.subagents.clear();
    let Some(parent) = app.session_state.active_session_id.as_ref() else {
        return false;
    };
    let project = app.navigation_tabs.project_path.clone();
    let directory = app.known_session_directory(parent).filter(|directory| !directory.is_empty());
    app.subagents.scope = Some(Scope {
        parent: parent.clone(),
        project,
        directory,
        gateway_generation: app.session_state.gateway_user_generation,
    });
    true
}

fn reveal(app: &mut App) {
    if work_panel(app) {
        app.subagents.separate_visible = false;
        app.navigation_workspace.work_resource_mode = WorkResourceMode::Subagents;
        app.navigation_workspace.work_resources_visible = true;
        app.navigation_workspace.work_chat_fullscreen = false;
        app.navigation_workspace.work_chat_half_fullscreen = false;
    } else if app.mobile_layout.mode() == LayoutMode::Desktop {
        app.subagents.separate_visible = false;
        app.navigation_workspace.code_resource_mode = WorkResourceMode::Subagents;
        if !crate::app::views::project::work_resources::code_resources_visible(app) {
            app.navigation_panels.show_diff = true;
        }
        app.chat_interaction.chat_panel_fullscreen = false;
        app.chat_interaction.chat_panel_half_fullscreen = false;
    } else {
        app.subagents.separate_visible = true;
    }
    app.session_state.input_popovers.agent_sessions = false;
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    match event {
        Event::OpenRoster => {
            if !project_visible(app) || !bind_scope(app) {
                return Task::none();
            }
            app.subagents.selected = None;
            reveal(app);
            refresh(app, true)
        }
        Event::Open(id) => {
            if !project_visible(app) || id.trim().is_empty() || !bind_scope(app) {
                return Task::none();
            }
            app.subagents.composers.entry(id.clone()).or_default();
            app.subagents.selected = Some(Detail {
                id,
                summary: Load::default(),
                history: Load::default(),
                requested_history: None,
                scroll: iced::widget::Id::unique(),
                follow_latest: false,
                interaction: history::Interaction::default(),
            });
            reveal(app);
            refresh(app, true)
        }
        Event::Back => {
            app.subagents.selected = None;
            refresh_visible(app)
        }
        Event::Close => {
            app.subagents.close_separate();
            Task::none()
        }
        Event::Refresh if should_poll(app) => refresh(app, true),
        Event::Tick if should_poll(app) => refresh(app, false),
        Event::RosterLoaded(request, mut data)
            if app.subagents.is_current(app) && app.subagents.roster.pending == Some(request) =>
        {
            if let Some(rows) = data.as_mut() {
                recover_role_keys(app, rows);
            }
            app.subagents.roster.finish(request, data);
            Task::none()
        }
        Event::HistoryLoaded(request, data) if app.subagents.is_current(app) => {
            if let Some(detail) = &mut app.subagents.selected
                && detail.history.pending == Some(request)
            {
                let mut changed = false;
                if let Some(next) = &data {
                    changed = detail
                        .history
                        .value
                        .as_ref()
                        .is_none_or(|previous| previous.chat != next.chat);
                    detail.interaction.refresh_selection(detail.history.value.as_deref(), next);
                }
                detail.history.finish(request, data);
                if changed && detail.follow_latest {
                    return iced::widget::operation::snap_to(
                        detail.scroll.clone(),
                        iced::widget::scrollable::RelativeOffset::END,
                    );
                }
            }
            Task::none()
        }
        Event::DetailLoaded(request, data)
            if app.subagents.is_current(app)
                && app
                    .subagents
                    .selected
                    .as_ref()
                    .is_some_and(|detail| detail.summary.pending == Some(request)) =>
        {
            if let Some(detail) = &mut app.subagents.selected {
                let data = data.filter(|row| row.session_id == detail.id);
                detail.summary.finish(request, data);
            }
            refresh_history(app, false)
        }
        Event::Transcript(id, action) if detail_visible(app) && app.subagents.is_current(app) => {
            match app.subagents.selected.as_mut().filter(|detail| detail.scroll == id) {
                Some(detail) => history::update(detail, action),
                None => Task::none(),
            }
        }
        Event::Composer(id, action) if detail_visible(app) && app.subagents.is_current(app) => {
            handle_composer(app, id, action)
        }
        Event::ComposerFinished(request, child, success) if app.subagents.is_current(app) => {
            finish_composer(app, &child, request, success)
        }
        _ => Task::none(),
    }
}

fn refresh(app: &mut App, force: bool) -> Task<Message> {
    if !bind_scope(app) {
        return Task::none();
    }

    let mut tasks = Vec::new();
    if app.subagents.roster.pending.is_none() && roster_due(app, force) {
        let request = app.subagents.next_request();
        app.subagents.roster.pending = Some(request);
        app.subagents.last_roster_request = Some(Instant::now());
        let scope = app.subagents.scope.as_ref().expect("bound subagent scope");
        let (parent, directory) = (scope.parent.clone(), scope.directory.clone());
        let client = crate::app::gateway_client();
        tasks.push(Task::perform(
            async move { client.ok()?.session_subagents(&parent, directory.as_deref()).await.ok() },
            move |result| message(Event::RosterLoaded(request, result)),
        ));
    }

    if detail_visible(app)
        && let Some(detail) = &app.subagents.selected
        && detail.summary.pending.is_none()
    {
        let child = detail.id.clone();
        let request = app.subagents.next_request();
        let detail = app.subagents.selected.as_mut().expect("selected subagent");
        detail.summary.pending = Some(request);
        let scope = app.subagents.scope.as_ref().expect("bound subagent scope");
        let (parent, directory) = (scope.parent.clone(), scope.directory.clone());
        let client = crate::app::gateway_client();
        tasks.push(Task::perform(
            async move {
                client.ok()?.session_subagent(&parent, &child, directory.as_deref()).await.ok()
            },
            move |result| message(Event::DetailLoaded(request, result)),
        ));
        if force {
            tasks.push(refresh_history(app, true));
        }
    } else {
        tasks.push(refresh_history(app, force));
    }
    Task::batch(tasks)
}

fn refresh_history(app: &mut App, force: bool) -> Task<Message> {
    let Some(detail) = app.subagents.selected.as_ref().filter(|_| detail_visible(app)) else {
        return Task::none();
    };
    let entry = entry(app, &detail.id);
    let turn = detail.summary.value.as_ref().and_then(|summary| summary.turn);
    let version = (entry.status, entry.updated_ms, turn);
    if detail.history.pending.is_some()
        || (!force
            && !entry.status.is_active()
            && !detail.history.failed
            && detail.requested_history == Some(version))
    {
        return Task::none();
    }

    let child = detail.id.clone();
    let request = app.subagents.next_request();
    let detail = app.subagents.selected.as_mut().expect("selected subagent");
    detail.history.pending = Some(request);
    detail.requested_history = Some(version);
    let scope = app.subagents.scope.as_ref().expect("bound subagent scope");
    let (parent, directory) = (scope.parent.clone(), scope.directory.clone());
    let client = crate::app::gateway_client();
    Task::perform(
        async move {
            client
                .ok()?
                .session_subagent_messages::<Vec<ChatMessage>>(
                    &parent,
                    &child,
                    directory.as_deref(),
                )
                .await
                .ok()
                .map(|messages| Arc::new(Transcript::new(messages)))
        },
        move |result| message(Event::HistoryLoaded(request, result)),
    )
}

fn handle_composer(app: &mut App, id: iced::widget::Id, action: composer::Action) -> Task<Message> {
    use composer::{Action, Request};

    let Some(detail) = app.subagents.selected.as_ref().filter(|detail| detail.scroll == id) else {
        return Task::none();
    };
    let child = detail.id.clone();
    let summary = detail.summary.value.as_ref();
    let Some(state) = app.subagents.composers.get_mut(&child) else {
        return Task::none();
    };
    if let Action::Edit(action) = action {
        state.edit(action);
        return Task::none();
    }
    if state.pending.is_some() {
        return Task::none();
    }
    let operation = match action {
        Action::Send if summary.is_some_and(|summary| summary.can_followup) => {
            let Some(prompt) = state.prompt() else {
                return Task::none();
            };
            Request::Followup(prompt)
        }
        Action::Interrupt(turn)
            if summary
                .is_some_and(|summary| summary.can_interrupt && summary.turn == Some(turn)) =>
        {
            Request::Interrupt(turn)
        }
        _ => return Task::none(),
    };
    let request = app.subagents.next_request();
    app.subagents.composers.get_mut(&child).expect("selected subagent composer").pending =
        Some((request, operation.kind()));
    let scope = app.subagents.scope.as_ref().expect("bound subagent scope");
    let (parent, directory) = (scope.parent.clone(), scope.directory.clone());
    let client = crate::app::gateway_client();
    Task::perform(
        async move {
            let success = if let Ok(client) = client {
                match operation {
                    Request::Followup(prompt) => client
                        .session_subagent_followup(&parent, &child, directory.as_deref(), &prompt)
                        .await
                        .is_ok(),
                    Request::Interrupt(turn) => client
                        .session_subagent_interrupt(&parent, &child, directory.as_deref(), turn)
                        .await
                        .is_ok(),
                }
            } else {
                false
            };
            (child, success)
        },
        move |(child, success)| message(Event::ComposerFinished(request, child, success)),
    )
}

fn finish_composer(app: &mut App, child: &str, request: u64, success: bool) -> Task<Message> {
    let Some(kind) =
        app.subagents.composers.get_mut(child).and_then(|state| state.finish(request, success))
    else {
        return Task::none();
    };
    if let Some(detail) = app.subagents.selected.as_mut().filter(|detail| detail.id == child) {
        detail.summary.pending = None;
        if success {
            match kind {
                composer::RequestKind::Followup => detail.follow_latest = true,
                composer::RequestKind::Interrupt(turn) => {
                    if let Some(summary) = detail.summary.value.as_mut()
                        && summary.turn == Some(turn)
                    {
                        summary.can_interrupt = false;
                    }
                }
            }
        }
    }
    let refresh = refresh_visible(app);
    if success {
        refresh
    } else {
        let feedback = app.show_localized_toast(
            crate::app::state::ToastKind::Error,
            kind.error_label(),
            vec![],
        );
        Task::batch([refresh, feedback])
    }
}

fn roster_due(app: &App, force: bool) -> bool {
    let active = app.current_session_is_requesting()
        || app.subagents.roster.value.iter().flatten().any(|row| {
            matches!(row.status, GatewaySubagentStatus::Queued | GatewaySubagentStatus::Running)
        });
    let interval = Duration::from_secs(if active { 3 } else { 30 });
    force || app.subagents.last_roster_request.is_none_or(|last| last.elapsed() >= interval)
}

fn recover_role_keys(app: &App, rows: &mut [GatewaySubagentSummary]) {
    use desktop_chat_tools::tools::tool_parse::agent_tool_session_payloads_from_content;

    let previous_agents = app
        .subagents
        .roster
        .value
        .iter()
        .flatten()
        .filter_map(|row| row.agent.as_ref().map(|agent| (row.session_id.as_str(), agent)))
        .collect::<HashMap<_, _>>();
    let mut missing = HashMap::new();
    for (index, row) in rows.iter_mut().enumerate() {
        if row.agent.is_none() {
            row.agent = previous_agents.get(row.session_id.as_str()).map(|agent| (*agent).clone());
        }
        if row.agent.is_none() {
            missing.insert(row.session_id.clone(), index);
        }
    }
    for chat in app.chat_view.chat.iter().rev() {
        if missing.is_empty() {
            break;
        }
        if !matches!(chat.role, ChatRole::Assistant | ChatRole::Tool) {
            continue;
        }
        for payload in agent_tool_session_payloads_from_content(&chat.content).into_iter().rev() {
            if !payload.agent.trim().is_empty()
                && let Some(index) = missing.remove(&payload.child_session_id)
            {
                rows[index].agent = Some(payload.agent);
            }
        }
    }
}

fn projected(entry: &GatewaySubagentSummary, now: u64) -> Entry {
    let status = match entry.status {
        GatewaySubagentStatus::Queued => Status::Queued,
        GatewaySubagentStatus::Running => Status::Running,
        GatewaySubagentStatus::Succeeded => Status::Completed,
        GatewaySubagentStatus::Failed => Status::Failed,
        GatewaySubagentStatus::Cancelled if entry.can_followup => Status::Interrupted,
        GatewaySubagentStatus::Cancelled => Status::Cancelled,
        GatewaySubagentStatus::Unknown => Status::Unknown,
    };
    let end = if status.is_active() { Some(now) } else { entry.finished_at_ms };
    let elapsed = entry.started_at_ms.zip(end).map(|(start, end)| end.saturating_sub(start) / 1000);
    Entry {
        session_id: entry.session_id.clone(),
        agent: entry.agent.clone().unwrap_or_default(),
        title: entry.title.clone(),
        task: entry.task.clone().unwrap_or_default(),
        status,
        elapsed,
        finished_ms: entry.finished_at_ms,
        updated_ms: entry.updated_at_ms,
    }
}

fn roster(app: &App) -> Vec<Entry> {
    if !app.subagents.is_current(app) {
        return Vec::new();
    }
    let now = crate::app::time::now_ms();
    app.subagents.roster.value.iter().flatten().map(|row| projected(row, now)).collect()
}

fn entry(app: &App, child: &str) -> Entry {
    if let Some(summary) = app
        .subagents
        .selected
        .as_ref()
        .filter(|detail| detail.id == child)
        .and_then(|detail| detail.summary.value.as_ref())
    {
        let mut entry = projected(summary, crate::app::time::now_ms());
        if entry.agent.is_empty()
            && let Some(agent) = app
                .subagents
                .roster
                .value
                .iter()
                .flatten()
                .find(|row| row.session_id == child)
                .and_then(|row| row.agent.as_ref())
        {
            entry.agent.clone_from(agent);
        }
        return entry;
    }
    if let Some(row) =
        app.subagents.roster.value.iter().flatten().find(|row| row.session_id == child)
    {
        return projected(row, crate::app::time::now_ms());
    }
    let active =
        crate::app::components::input_panel::agent_sessions::cached_running_agent_sessions(app);
    let row = active.iter().find(|row| row.session_id == child);
    Entry {
        session_id: child.to_owned(),
        agent: row.map(|row| row.agent.clone()).unwrap_or_default(),
        title: row.map(|row| row.title.clone()).unwrap_or_default(),
        task: row.map(|row| row.task.clone()).unwrap_or_default(),
        status: row.map_or(Status::Unknown, |row| match row.status {
            crate::app::session::AgentChildSessionStatus::Running => Status::Running,
            crate::app::session::AgentChildSessionStatus::Waiting => Status::Waiting,
        }),
        elapsed: None,
        finished_ms: None,
        updated_ms: 0,
    }
}

#[cfg(test)]
mod tests;

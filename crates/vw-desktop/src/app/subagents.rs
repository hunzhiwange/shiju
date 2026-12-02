//! Current conversation's read-only subagent inspector.

use std::{collections::HashMap, fmt, sync::Arc, time::Duration};

use desktop_workspace::views::project::layout::subagents::{Action, Entry, Status};
use iced::Task;
use session_ui_types::{ChatMessage, ChatRole};
use vw_gateway_client::{GatewaySubagentStatus, GatewaySubagentSummary};
use web_time::Instant;

use crate::app::message::ViewMessage;
use crate::app::state::{LayoutMode, WorkResourceMode, WorkspaceMode};
use crate::app::{App, Message, Screen};

mod pane;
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
    HistoryLoaded(u64, Option<Arc<[TranscriptItem]>>),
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
            Self::HistoryLoaded(..) => "HistoryLoaded",
        })
    }
}

#[derive(Default)]
pub(crate) struct State {
    scope: Option<Scope>,
    roster: Load<Vec<GatewaySubagentSummary>>,
    last_roster_request: Option<Instant>,
    selected: Option<Detail>,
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

#[derive(Default)]
struct Load<T> {
    value: Option<T>,
    pending: Option<u64>,
    failed: bool,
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
    history: Load<Arc<[TranscriptItem]>>,
    loaded_at_status: Status,
    scroll: iced::widget::Id,
}

pub enum TranscriptItem {
    Text { role: ChatRole, body: String },
    Tool { name: String, status: String },
}

fn transcript(messages: Vec<ChatMessage>) -> Arc<[TranscriptItem]> {
    use desktop_chat_tools::tools::tool_parse::{tool_name_from_raw, tool_status_from_raw};
    use desktop_chat_view::message_view::{ParsedChatBlock, parse::owned_blocks_from_raw};

    let mut items = Vec::new();
    for ChatMessage { role, content, .. } in messages {
        match role {
            ChatRole::User if !content.trim().is_empty() => {
                items.push(TranscriptItem::Text { role, body: content });
            }
            ChatRole::Assistant | ChatRole::Tool => {
                for block in owned_blocks_from_raw(&content) {
                    match block {
                        ParsedChatBlock::Text { content }
                            if !content.trim().is_empty() && role == ChatRole::Assistant =>
                        {
                            items.push(TranscriptItem::Text { role, body: content });
                        }
                        ParsedChatBlock::Tool { raw } => {
                            if let Some(name) = tool_name_from_raw(&raw) {
                                let status = tool_status_from_raw(&raw).unwrap_or_default();
                                items.push(TranscriptItem::Tool { name, status });
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    items.into()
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
        && if work_panel(app) {
            app.navigation_workspace.work_resources_visible
                && !app.navigation_workspace.work_chat_fullscreen
                && !app.navigation_workspace.work_chat_half_fullscreen
                && matches!(
                    app.navigation_workspace.work_resource_mode,
                    WorkResourceMode::Overview | WorkResourceMode::Subagents
                )
        } else {
            separate_visible(app)
        }
}

pub(crate) fn refresh_visible(app: &mut App) -> Task<Message> {
    if should_poll(app) { refresh(app, true) } else { Task::none() }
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
            app.subagents.selected = Some(Detail {
                id,
                history: Load::default(),
                loaded_at_status: Status::Unknown,
                scroll: iced::widget::Id::unique(),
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
            if let Some(detail) = &mut app.subagents.selected {
                detail.history.finish(request, data);
            }
            Task::none()
        }
        _ => Task::none(),
    }
}

fn refresh(app: &mut App, force: bool) -> Task<Message> {
    if !bind_scope(app) {
        return Task::none();
    }

    let detail_visible = !work_panel(app)
        || app.navigation_workspace.work_resource_mode == WorkResourceMode::Subagents;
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

    let child = app.subagents.selected.as_ref().filter(|_| detail_visible).and_then(|detail| {
        let status = entry(app, &detail.id).status;
        (detail.history.pending.is_none()
            && (force || status.is_active() || status != detail.loaded_at_status))
            .then(|| (detail.id.clone(), status))
    });
    if let Some((child, status)) = child {
        let request = app.subagents.next_request();
        let detail = app.subagents.selected.as_mut().expect("selected subagent");
        detail.history.pending = Some(request);
        detail.loaded_at_status = status;
        let scope = app.subagents.scope.as_ref().expect("bound subagent scope");
        let (parent, directory) = (scope.parent.clone(), scope.directory.clone());
        let client = crate::app::gateway_client();
        tasks.push(Task::perform(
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
                    .map(transcript)
            },
            move |result| message(Event::HistoryLoaded(request, result)),
        ));
    }
    Task::batch(tasks)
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
        updated_ms: 0,
    }
}

#[cfg(test)]
mod tests;

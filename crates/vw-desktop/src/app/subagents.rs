use std::{collections::HashMap, fmt, sync::Arc, time::Duration};

use desktop_workspace::views::project::layout::subagents::{Action, Entry, Status};
use gateway_interaction::{SessionMcpTool, SessionMcpToolsQuery};
use iced::Task;
#[cfg(test)]
use session_ui_types::ChatMessage;
use session_ui_types::ChatRole;
use vw_gateway_client::{GatewaySubagentStatus, GatewaySubagentSummary};
use web_time::Instant;

use crate::app::message::ViewMessage;
use crate::app::session::SharedChatMessages;
use crate::app::state::{LayoutMode, WorkResourceMode, WorkspaceMode};
use crate::app::{App, Message, Screen};

pub(crate) mod collaboration;
mod composer;
mod composer_context;
pub(crate) mod execution;
pub(super) mod history;
mod live;
mod pane;
mod tools;
use history::Transcript;
pub(crate) use pane::{summary, view};

#[derive(Clone)]
pub enum Event {
    Collaboration(collaboration::Event),
    OpenRoster,
    Open(String),
    Back,
    Close,
    Refresh,
    Tick,
    RosterLoaded(u64, Option<Vec<GatewaySubagentSummary>>),
    DetailLoaded(u64, Option<GatewaySubagentSummary>),
    HistoryLoaded(u64, Option<Arc<Transcript>>),
    ExecutionHistoryLoaded(u64, Option<Arc<Transcript>>, Option<String>),
    McpToolsLoaded(u64, SessionMcpToolsQuery, Result<Vec<SessionMcpTool>, String>),
    Transcript(iced::widget::Id, history::Action),
    Composer(iced::widget::Id, composer::Action),
    ComposerFinished(u64, String, bool, ReplySource),
    Live(iced::widget::Id, u64, live::Action),
    ExecutionLive(iced::widget::Id, u64, live::Action),
}

#[derive(Clone, Copy)]
pub enum ReplySource {
    Subagent,
    Execution,
}

impl fmt::Debug for Event {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Collaboration(..) => "Collaboration",
            Self::OpenRoster => "OpenRoster",
            Self::Open(_) => "Open",
            Self::Back => "Back",
            Self::Close => "Close",
            Self::Refresh => "Refresh",
            Self::Tick => "Tick",
            Self::RosterLoaded(..) => "RosterLoaded",
            Self::DetailLoaded(..) => "DetailLoaded",
            Self::HistoryLoaded(..) => "HistoryLoaded",
            Self::ExecutionHistoryLoaded(..) => "ExecutionHistoryLoaded",
            Self::McpToolsLoaded(..) => "McpToolsLoaded",
            Self::Transcript(..) => "Transcript",
            Self::Composer(..) => "Composer",
            Self::ComposerFinished(..) => "ComposerFinished",
            Self::Live(..) => "Live",
            Self::ExecutionLive(..) => "ExecutionLive",
        })
    }
}

#[derive(Default)]
pub(crate) struct State {
    graphs: collaboration::GraphCache,
    scope: Option<Scope>,
    roster: Load<Vec<GatewaySubagentSummary>>,
    last_roster_request: Option<Instant>,
    selected: Option<Detail>,
    pub(in crate::app) execution: Option<execution::Selection>,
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
    collaboration: bool,
    id: String,
    summary: Load<GatewaySubagentSummary>,
    history: Load<Arc<Transcript>>,
    mcp_tools: Load<(SessionMcpToolsQuery, Vec<SessionMcpTool>)>,
    projection: Option<Transcript>,
    plan_run_projection: Option<(SharedChatMessages, bool, Transcript)>,
    live: live::State,
    requested_history: Option<(Status, u64, Option<u64>)>,
    scroll: iced::widget::Id,
    follow_latest: bool,
    viewport_height: f32,
    interaction: history::Interaction,
}

impl Detail {
    fn new(id: String) -> Self {
        Self {
            id,
            collaboration: false,
            summary: Load::default(),
            history: Load::default(),
            mcp_tools: Load::default(),
            projection: None,
            plan_run_projection: None,
            live: live::State::default(),
            requested_history: None,
            scroll: iced::widget::Id::unique(),
            follow_latest: true,
            viewport_height: 0.0,
            interaction: history::Interaction::default(),
        }
    }

    fn displayed_history(&self) -> Option<&Transcript> {
        self.projection.as_ref()
            .or_else(|| self.plan_run_projection.as_ref().map(|(_, _, chat)| chat))
            .or(self.history.value.as_deref())
    }

    fn rebuild_projection(&mut self) {
        self.projection = self.live.turn.as_ref().and_then(|turn| {
            Transcript::with_live(self.history.value.as_deref(), turn)
        });
    }

    fn sync_live_tail(&mut self) {
        if let (Some(transcript), Some(turn)) = (&mut self.projection, &self.live.turn) {
            transcript.sync_live_tail(turn);
        }
    }

    fn has_live_projection(&self) -> bool {
        self.projection.is_some() && self.live.turn.as_ref().is_some_and(|turn| !turn.finished)
    }
}

pub(crate) fn sync_plan_run_history(app: &mut App, child: &str) -> Task<Message> {
    if update_plan_run_projection(app, child) { snap_detail(app) } else { Task::none() }
}

fn update_plan_run_projection(app: &mut App, child: &str) -> bool {
    if !detail_visible(app) || !app.subagents.is_current(app) {
        return false;
    }
    let Some(detail) = app.subagents.selected.as_ref().filter(|detail| {
        detail.id == child && detail.summary.value.as_ref().is_some_and(|summary| summary.plan_run)
    }) else {
        return false;
    };
    let running = app.session_is_requesting(child);
    if !running && detail.history.value.as_ref().is_some_and(|chat| !chat.is_empty()) {
        return app
            .subagents
            .selected
            .as_mut()
            .expect("selected plan session")
            .plan_run_projection
            .take()
            .is_some();
    }
    let Some(chat) = app.cached_chat_messages(child) else { return false };
    if detail
        .plan_run_projection
        .as_ref()
        .is_some_and(|(source, active, _)| Arc::ptr_eq(source, &chat) && *active == running)
    {
        return false;
    }
    let ids = app.cached_chat_message_ids(child).unwrap_or_default();
    let transcript = Transcript::from_plan_run(&chat, ids, running);
    let detail = app.subagents.selected.as_mut().expect("selected plan session");
    let previous = detail
        .plan_run_projection
        .as_ref()
        .map(|(_, _, chat)| chat)
        .or(detail.history.value.as_deref());
    detail.interaction.refresh_selection(previous, &transcript);
    detail.plan_run_projection = Some((chat, running, transcript));
    true
}

fn snap_detail(app: &App) -> Task<Message> {
    app.subagents.selected.as_ref().filter(|detail| detail.follow_latest).map_or_else(Task::none, |detail| {
        iced::widget::operation::snap_to(detail.scroll.clone(), iced::widget::scrollable::RelativeOffset::END)
    })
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
    Message::View(Box::new(ViewMessage::Subagents(event)))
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
    visible_detail(app)?.interaction.selected_text()
}

fn visible_detail(app: &App) -> Option<&Detail> {
    if execution::current_run(app).is_some() {
        return app.subagents.execution.as_ref().map(|execution| &execution.detail);
    }
    if detail_visible(app) && app.subagents.is_current(app) {
        return app.subagents.selected.as_ref();
    }
    None
}

pub(crate) fn tool_detail_visible(app: &App, panel: &iced::widget::Id) -> bool {
    !app.navigation_panels.show_system_settings
        && visible_detail(app).is_some_and(|detail| &detail.scroll == panel)
}

pub(crate) fn invalidate_tool_detail(app: &mut App) {
    let panel = app.chat_interaction.tool_detail_dialog.as_ref().and_then(|dialog| dialog.panel.as_ref());
    if panel.is_some_and(|panel| !tool_detail_visible(app, panel)) {
        app.chat_interaction.tool_detail_dialog = None;
    }
}

fn visible_detail_mut(app: &mut App) -> Option<&mut Detail> {
    if execution::current_run(app).is_some() {
        return app.subagents.execution.as_mut().map(|execution| &mut execution.detail);
    }
    if detail_visible(app) && app.subagents.is_current(app) {
        return app.subagents.selected.as_mut();
    }
    None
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
    project_visible(app) && app.session_state.active_session_id.is_some()
}

pub(crate) fn is_roster_active(app: &App) -> bool {
    project_visible(app)
        && app.subagents.is_current(app)
        && app.subagents.roster.value.iter().flatten().any(|row| projected_status(row).is_active())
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

pub(crate) fn is_streaming(app: &App) -> bool {
    detail_visible(app)
        && app.subagents.is_current(app)
        && app.subagents.selected.as_ref().is_some_and(|detail| {
            detail.live.turn.as_ref().is_some_and(|turn| !turn.finished)
        })
}

fn composer_root(app: &App) -> Option<&str> {
    if let Some(run) = execution::current_run(app) {
        return run.directory;
    }
    let scope = app.subagents.scope.as_ref()?;
    scope.directory.as_deref().or(scope.project.as_deref())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn draft_attachments_mut<'a>(app: &'a mut App, composer: &iced::widget::Id) -> Option<&'a mut [String]> {
    let child = visible_detail(app).filter(|detail| &detail.scroll == composer)?.id.clone();
    let draft = app.subagents.composers.get_mut(&child).filter(|draft| !draft.is_sending())?;
    Some(&mut draft.context.files)
}

pub(crate) fn refresh_composer_file_cache(app: &mut App) {
    let Some(child) = visible_detail(app).map(|detail| detail.id.clone()) else { return };
    if app.subagents.composers.get(&child)
        .is_some_and(|draft| draft.context.suggestions.show_file_search)
    {
        composer_context::refresh_files(app, &child);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn dictation_target(app: &App, session: &str) -> Option<crate::app::message::voice_draft::Composer> {
    let detail = visible_detail(app).filter(|detail| detail.id == session)?;
    Some(crate::app::message::voice_draft::Composer::Panel {
        session: session.to_owned(),
        view: detail.scroll.clone(),
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn dictation_session<'a>(app: &App, target: &'a crate::app::message::voice_draft::Composer) -> Option<&'a str> {
    let crate::app::message::voice_draft::Composer::Panel { session, view } = target else {
        return None;
    };
    visible_detail(app).filter(|detail| detail.id == *session && detail.scroll == *view)?;
    Some(session)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn dictation_editor<'a>(
    app: &'a App,
    target: &crate::app::message::voice_draft::Composer,
) -> Option<&'a iced::widget::text_editor::Content> {
    app.subagents.composers.get(dictation_session(app, target)?).map(|draft| &draft.editor)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn paste_dictation(
    app: &mut App,
    target: &crate::app::message::voice_draft::Composer,
    cursor: Option<iced::widget::text_editor::Cursor>,
    text: String,
) {
    let Some(session) = dictation_session(app, target) else { return };
    if let Some(draft) = app.subagents.composers.get_mut(session).filter(|draft| !draft.is_sending()) {
        desktop_voice_ui::message::voice::paste(&mut draft.editor, cursor, text);
        draft.accepted = None;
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
        app.navigation_workspace.code_resources_hidden = false;
        app.navigation_workspace.code_resource_mode = WorkResourceMode::Subagents;
        if !crate::app::views::project::work_resources::code_resources_visible(app) {
            app.navigation_panels.show_diff = true;
        }
        app.chat_interaction.chat_panel_fullscreen = false;
        app.chat_interaction.chat_panel_half_fullscreen = false;
    } else {
        app.subagents.separate_visible = true;
    }
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    match event {
        Event::Collaboration(event) => collaboration::update(app, event),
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
            let mut detail = Detail::new(id);
            detail.collaboration = collaboration::controlled(app, &detail.id);
            app.subagents.selected = Some(detail);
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
        Event::Refresh if execution::current_run(app).is_some() => {
            execution::refresh_with_stream(app)
        }
        Event::Refresh if should_poll(app) => refresh(app, true),
        Event::Tick if should_poll(app) => refresh(app, false),
        Event::RosterLoaded(request, mut data)
            if app.subagents.is_current(app) && app.subagents.roster.pending == Some(request) =>
        {
            if let Some(rows) = data.as_mut() {
                recover_role_keys(app, rows);
                recover_plan_run_activity(app, rows);
            }
            app.subagents.roster.finish(request, data);
            Task::none()
        }
        Event::HistoryLoaded(request, data) if app.subagents.is_current(app) => {
            if let Some(detail) = app.subagents.selected.as_mut().filter(|detail| detail.history.pending == Some(request)) {
                let changed = apply_history(detail, request, data);
                let child = detail.id.clone();
                if update_plan_run_projection(app, &child) || changed {
                    return snap_detail(app);
                }
            }
            Task::none()
        }
        Event::ExecutionHistoryLoaded(request, history, agent) => {
            execution::history_loaded(app, request, history, agent)
        }
        Event::McpToolsLoaded(request, scope, result) => {
            composer_context::mcp_tools_loaded(app, request, scope, result)
        }
        Event::DetailLoaded(request, data)
            if app.subagents.is_current(app)
                && app
                    .subagents
                    .selected
                    .as_ref()
                    .is_some_and(|detail| detail.summary.pending == Some(request)) =>
        {
            let child = app.subagents.selected.as_ref().expect("selected subagent").id.clone();
            let mut data = data.filter(|row| row.session_id == child);
            if let Some(row) = data.as_mut() {
                recover_plan_run_activity(app, std::slice::from_mut(row));
            }
            let detail = app.subagents.selected.as_mut().expect("selected subagent");
            detail.summary.finish(request, data);
            Task::batch([
                sync_plan_run_history(app, &child),
                refresh_history(app, false),
                if collaboration::controlled(app, &child) { Task::none() } else { live::subscribe(app) },
            ])
        }
        Event::Transcript(id, history::Action::Tool(tools::Action::OpenDetail(message, tool, raw))) => {
            if !tool_detail_visible(app, &id) {
                return Task::none();
            }
            crate::app::message::chat::input::handle_open_tool_detail(app, message, tool, raw, Some(id))
        }
        Event::Transcript(id, action) => {
            match visible_detail_mut(app).filter(|detail| detail.scroll == id) {
                Some(detail) => history::update(detail, action),
                None => Task::none(),
            }
        }
        Event::Composer(id, action) => {
            handle_composer(app, id, action)
        }
        Event::ComposerFinished(request, child, success, source)
            if matches!(source, ReplySource::Execution) || app.subagents.is_current(app) =>
        {
            finish_composer(app, &child, request, success, source)
        }
        Event::Live(id, turn, action) if app.subagents.is_current(app) => {
            live::update(app, id, turn, action)
        }
        Event::ExecutionLive(id, request, action) => execution::update_live(app, id, request, action),
        _ => Task::none(),
    }
}

fn apply_history(detail: &mut Detail, request: u64, history: Option<Arc<Transcript>>) -> bool {
    if detail.history.pending != Some(request) {
        return false;
    }
    let changed = history.as_ref().is_some_and(|next| {
        detail.history.value.as_ref().is_none_or(|previous| {
            previous.chat != next.chat || previous.ids != next.ids
        })
    });
    if let Some(next) = history.as_ref().filter(|_| changed) {
        detail.interaction.refresh_selection(detail.history.value.as_deref(), next);
    }
    detail.history.finish(request, history);
    if changed {
        detail.rebuild_projection();
    }
    changed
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
    let controlled = collaboration::controlled(app, &child);
    if controlled && !collaboration::may_open(app, &child) {
        return Task::none();
    }
    let request = app.subagents.next_request();
    let detail = app.subagents.selected.as_mut().expect("selected subagent");
    detail.history.pending = Some(request);
    detail.requested_history = Some(version);
    let scope = app.subagents.scope.as_ref().expect("bound subagent scope");
    let (parent, directory) = (scope.parent.clone(), scope.directory.clone());
    let client = crate::app::gateway_client();
    Task::perform(
        async move {
            let client = client.ok()?;
            gateway_session::GatewaySessionClient::new(client.transport().clone())
                .session_subagent_history(&parent, &child, directory.as_deref()).await
                .ok().map(|mut records| {
                    if controlled { collaboration::redact(&mut records); }
                    Arc::new(Transcript::from_records(records))
                })
        },
        move |result| message(Event::HistoryLoaded(request, result)),
    )
}

fn handle_composer(app: &mut App, id: iced::widget::Id, action: composer::Action) -> Task<Message> {
    use composer::{Action, Request};

    let Some(detail) = visible_detail(app).filter(|detail| detail.scroll == id) else {
        return Task::none();
    };
    if collaboration::controlled(app, &detail.id) { return Task::none(); }
    let child = detail.id.clone();
    let summary = detail.summary.value.as_ref();
    let action = match action {
        Action::Input(desktop_chat_input::input_panel::slice_message::Message::SendPressed) => Action::Send,
        Action::Input(input) => return composer_context::update_input(app, &child, id, input),
        Action::Context(action) => return composer_context::update(app, &child, id, action),
        #[cfg(not(target_arch = "wasm32"))]
        Action::Voice(action) => {
            return composer_context::update_voice(app, &child, action);
        }
        action => action,
    };
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(action, Action::Send) && composer_context::recording_child(app, &child) {
        return Task::none();
    }
    let Some(state) = app.subagents.composers.get(&child) else {
        return Task::none();
    };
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
    let execution = execution::current_run(app)
        .map(|run| (run.session_id.to_owned(), run.directory.map(str::to_owned)));
    let request = app.subagents.next_request();
    app.subagents.composers.get_mut(&child).expect("selected subagent composer").pending =
        Some((request, operation.kind()));
    if let Some((session, directory)) = execution {
        let Request::Followup(prompt) = operation else { return Task::none() };
        return execution::send_reply(app, session, directory, request, prompt);
    }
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
        move |(child, success)| message(Event::ComposerFinished(request, child, success, ReplySource::Subagent)),
    )
}

fn finish_composer(
    app: &mut App, child: &str, request: u64, success: bool, source: ReplySource,
) -> Task<Message> {
    let Some(kind) =
        app.subagents.composers.get_mut(child).and_then(|state| state.finish(request, success))
    else {
        return Task::none();
    };
    if matches!(source, ReplySource::Execution) {
        if !execution::current_run(app).is_some_and(|run| run.session_id == child) {
            return Task::none();
        }
        let refresh = execution::after_reply(app, request, success);
        if success {
            return refresh;
        }
        let feedback =
            app.show_localized_toast(crate::app::state::ToastKind::Error, "发送回复失败", vec![]);
        return Task::batch([refresh, feedback]);
    }
    if let Some(detail) = app.subagents.selected.as_mut().filter(|detail| detail.id == child) {
        detail.summary.pending = None;
        if success {
            match kind {
                composer::RequestKind::Followup => {
                    detail.follow_latest = true;
                    detail.history.pending = None;
                }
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
    let active = app.current_session_is_requesting() || is_roster_active(app);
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

fn recover_plan_run_activity(app: &App, rows: &mut [GatewaySubagentSummary]) {
    use desktop_chat_tools::tools::workflow_view::{WorkflowNodeState, plan_run_subtask_activity};
    use desktop_chat_view::message_view::{ParsedChatBlock, parse::owned_blocks_from_raw};

    let mut plans = rows
        .iter_mut()
        .filter(|row| row.plan_run)
        .map(|row| (row.session_id.clone(), row))
        .collect::<HashMap<_, _>>();
    for chat in app.chat_view.chat.iter().rev() {
        if plans.is_empty() {
            break;
        }
        if !matches!(chat.role, ChatRole::Assistant | ChatRole::Tool)
            || !chat.content.contains("tool workflow_node")
        {
            continue;
        }
        for block in owned_blocks_from_raw(&chat.content).into_iter().rev() {
            let ParsedChatBlock::Tool { raw } = block else { continue };
            let Some((child, title, state)) = plan_run_subtask_activity(&raw) else { continue };
            let Some(row) = plans.remove(&child) else { continue };
            if row.title.is_empty() {
                row.title = title;
            }
            row.status = match state {
                WorkflowNodeState::Completed => GatewaySubagentStatus::Succeeded,
                WorkflowNodeState::Failed => GatewaySubagentStatus::Failed,
                WorkflowNodeState::Cancelled => GatewaySubagentStatus::Cancelled,
                WorkflowNodeState::Running | WorkflowNodeState::Waiting
                    if row.status == GatewaySubagentStatus::Unknown
                        && app.session_is_requesting(&child) =>
                {
                    GatewaySubagentStatus::Running
                }
                _ => row.status,
            };
        }
    }
}

fn projected_status(entry: &GatewaySubagentSummary) -> Status {
    match entry.status {
        GatewaySubagentStatus::Queued => Status::Queued,
        GatewaySubagentStatus::Running => Status::Running,
        GatewaySubagentStatus::Succeeded => Status::Completed,
        GatewaySubagentStatus::Failed => Status::Failed,
        GatewaySubagentStatus::Cancelled if entry.can_followup => Status::Interrupted,
        GatewaySubagentStatus::Cancelled => Status::Cancelled,
        GatewaySubagentStatus::Unknown if entry.initializing => Status::Initializing,
        GatewaySubagentStatus::Unknown => Status::Unknown,
    }
}

fn projected(entry: &GatewaySubagentSummary, now: u64) -> Entry {
    let status = projected_status(entry);
    let finished_ms = entry.finished_at_ms.filter(|_| status.is_finished());
    let end = if status.is_active() { Some(now) } else { finished_ms };
    let elapsed = entry.started_at_ms.zip(end).map(|(start, end)| end.saturating_sub(start) / 1000);
    Entry {
        session_id: entry.session_id.clone(),
        agent: entry.agent.clone().unwrap_or_default(),
        title: entry.title.clone(),
        task: entry.task.clone().unwrap_or_default(),
        status,
        elapsed,
        finished_ms,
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

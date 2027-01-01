use std::collections::{HashMap, HashSet};

use desktop_session::session::agent::EMPLOYEE_CHAT_PROFILE;
use desktop_terminal::message::TabCloseScope;
use gateway_interaction::{
    GatewayInteractionClient, PendingPermissionReplyDto, PendingPermissionRequestDto,
};
use iced::{
    Task,
    futures::{StreamExt, stream},
    widget::pane_grid,
    window,
};
use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};
use vw_api_project::ResolveProjectRequest;
use vw_api_types::cli_workbench::{
    CliWorkbenchAcpOptions, CliWorkbenchDraft, CliWorkbenchDraftAction, CliWorkbenchError,
    CliWorkbenchErrorCode as Code, CliWorkbenchMessage, CliWorkbenchProcessState as Process,
    CliWorkbenchProjects, CliWorkbenchRecoveryAction, CliWorkbenchRecoveryReason,
    CliWorkbenchRecoveryStatus, CliWorkbenchSession, CliWorkbenchTarget,
    CliWorkbenchTerminalCapability, CliWorkbenchTerminalOutput, SendCliWorkbenchMessage,
    StartCliWorkbenchSession,
};
use vw_gateway_client::GatewayClient;

use super::{
    AgentLaunch, App, Dialog, Message, Project, ProviderModelsSummary, SessionKey, Surface, Tab,
    Turn, WORKBENCH_SIDEBAR_COLLAPSED, Workbench, WorkbenchTaskMode, composer_context,
    conversation, launch_models, launch_preferences::ClientModelPreference, ssh,
};

pub(super) const TAB_ID: &str = "cli_workbench";
const SWITCHER_PROJECT_MISSING: &str = "目标项目不在工作台项目列表中";

#[derive(Clone)]
pub(crate) struct Scope(pub(super) gateway_endpoint::GatewayEndpoint);

impl PartialEq for Scope {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (&self.0, &other.0);
        a.normalized_host() == b.normalized_host()
            && a.port == b.port
            && a.tenant_scope() == b.tenant_scope()
            && a.user_id() == b.user_id()
            && a.auth.as_ref().and_then(|auth| auth.skey.as_ref())
                == b.auth.as_ref().and_then(|auth| auth.skey.as_ref())
    }
}

#[derive(Debug, Clone, serde::Deserialize)]
pub(crate) struct Agent {
    pub(crate) key: String,
    label: Option<String>,
    #[serde(default)]
    runtime: config_agent_profile::AgentRuntime,
    #[serde(default)]
    force_model_selection: bool,
    #[serde(skip)]
    pub(super) sources: Vec<AcpModelSourceCapability>,
}

impl Agent {
    pub(crate) fn label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.key)
    }

    pub(crate) fn supports(&self, source: AcpModelSource) -> bool {
        !(source == AcpModelSource::CliLocal && self.force_model_selection)
            && self.sources.contains(&AcpModelSourceCapability::Supported { source })
    }

    fn supports_workbench(&self, source: AcpModelSource) -> bool {
        if self.key == EMPLOYEE_CHAT_PROFILE {
            return self.matching_backend(None) == Some("employee-acp")
                && source == AcpModelSource::CliLocal;
        }
        self.supports(source)
    }

    pub(crate) fn matching_backend(&self, filter: Option<&str>) -> Option<&str> {
        match &self.runtime {
            config_agent_profile::AgentRuntime::Acp { backend }
                if filter.is_none_or(|filter| filter == backend.as_str()) =>
            {
                Some(backend.as_str())
            }
            _ => None,
        }
    }
}

pub(super) fn employee_target(target: &CliWorkbenchTarget) -> bool {
    matches!(target, CliWorkbenchTarget::Acp { agent }
        if agent == EMPLOYEE_CHAT_PROFILE)
}

pub(super) fn shiju_cli_target(target: &CliWorkbenchTarget) -> bool {
    matches!(
        target,
        CliWorkbenchTarget::NativeCli { app_id }
            if app_id == vw_api_types::cli_workbench::SHIJU_CLI_APP_ID
    )
}

pub(in crate::app) fn native_app_id(backend: &str) -> &str {
    match backend.strip_prefix("acp-").unwrap_or(backend) {
        "claude-code" => "claude",
        "gemini-cli" => "gemini",
        "grok" => "grokbuild",
        "antigravity" => "agy",
        backend => backend,
    }
}

pub(super) fn agent_native_app_id(agent: &Agent) -> Option<&str> {
    if agent.key == EMPLOYEE_CHAT_PROFILE {
        return None;
    }
    agent
        .matching_backend(None)
        .map(native_app_id)
        .filter(|&app_id| {
            app_id != vw_api_types::cli_workbench::SHIJU_CLI_APP_ID && app_id != "employee-acp"
        })
}

pub(super) fn agent_launch_profile<'a>(
    state: &'a Workbench,
    target: &CliWorkbenchTarget,
) -> Option<&'a Agent> {
    launch_profile(&state.agents, target)
}

pub(super) fn launch_profile<'a>(
    agents: &'a [Agent],
    target: &CliWorkbenchTarget,
) -> Option<&'a Agent> {
    match target {
        CliWorkbenchTarget::Acp { agent } => agents.iter().find(|profile| &profile.key == agent),
        CliWorkbenchTarget::NativeCli { app_id } => agents
            .iter()
            .filter(|agent| agent_native_app_id(agent) == Some(app_id.as_str()))
            .min_by(|left, right| {
                (left.key.strip_prefix("acp-") != Some(app_id.as_str()), &left.key)
                    .cmp(&(right.key.strip_prefix("acp-") != Some(app_id.as_str()), &right.key))
            }),
        _ => None,
    }
}

#[derive(Clone)]
pub(crate) struct ProjectUpdate {
    project: String,
    approvals: HashMap<String, PendingPermissionRequestDto>,
    approval_error: bool,
    drafts: Option<Vec<CliWorkbenchDraft>>,
    turns: Vec<(SessionKey, String, Result<CliWorkbenchMessage, CliWorkbenchError>)>,
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Terminal(Box<Event>),
    Recovery(super::recovery::Event),
    Open { backend: Option<String>, native_app: Option<String> },
    OpenProject(String),
    OpenSsh,
    Tick,
    TerminalTick,
    Window(window::Id, Action),
    Response(window::Id, u64, Action),
}

#[derive(Clone)]
pub(crate) struct DuplicateOutcome {
    target: CliWorkbenchTarget,
    custom_name: Option<String>,
    employee: Option<(String, desktop_session::session::agent::EmployeeTarget)>,
    auto_resume: bool,
    result: Result<CliWorkbenchSession, CliWorkbenchError>,
}

#[derive(Clone)]
pub(crate) enum Action {
    Collaboration(super::collaboration::Action),
    Ssh(ssh::Action),
    Refresh,
    RefreshAgentStatus,
    ProjectsLoaded(u64, u64, Result<(CliWorkbenchProjects, bool), Code>),
    NativeAppsLoaded(u64, Result<CliWorkbenchTerminalCapability, Code>),
    SessionsLoaded(u64, u64, Result<CliWorkbenchProjects, Code>),
    LegacySessionsLoaded(
        u64,
        u64,
        Vec<(String, Result<Vec<CliWorkbenchSession>, CliWorkbenchError>)>,
    ),
    SessionDetailsLoaded(u64, Vec<ProjectUpdate>),
    SelectProject(String),
    SelectSession(SessionKey),
    OpenAgentMenu(SessionKey, iced::Point),
    CloseAgentMenu,
    RenameAgent(SessionKey),
    ClearAgentName(SessionKey),
    DuplicateAgent(SessionKey),
    CopyAgentPath(SessionKey),
    StopAgent(SessionKey),
    CloseAgent(SessionKey),
    ClearDisconnectedAgents,
    ClearProjectDisconnectedAgents(String),
    ShowLocalTerminal,
    NewLocalShell,
    AgentsLoaded(u64, Result<Vec<Agent>, ()>),
    Start(String, u64, CliWorkbenchTarget, pane_grid::Pane),
    PickEmployee,
    LaunchMode(WorkbenchTaskMode),
    LaunchAgentQuery(String),
    LaunchAgentSelected(String),
    LaunchAutoResume(bool),
    LaunchRecoveryTargets(u64, Vec<CliWorkbenchTarget>),
    ChangeRecovery(SessionKey, bool),
    LaunchModel(launch_models::Action),
    LaunchNativeLoaded(desktop_session::message::chat::native::NativeReply),
    SessionNative(SessionKey, launch_models::Action),
    SessionNativeLoaded(SessionKey, u64, bool, vw_api_acp_model::native_options::AcpNativeResponse),
    LaunchModelsLoaded(u64, Result<Vec<ProviderModelsSummary>, ()>),
    Started(
        String,
        u64,
        CliWorkbenchTarget,
        pane_grid::Pane,
        Option<pane_grid::Direction>,
        bool,
        Result<CliWorkbenchSession, CliWorkbenchError>,
    ),
    TabDuplicated(
        String,
        u64,
        CliWorkbenchTarget,
        pane_grid::Pane,
        u64,
        Option<String>,
        bool,
        Result<CliWorkbenchSession, CliWorkbenchError>,
    ),
    LayoutDuplicated(
        String,
        u64,
        bool,
        desktop_terminal::workspace::SavedLayout<Option<usize>>,
        Vec<DuplicateOutcome>,
    ),
    ReconnectTerminal(SessionKey),
    Reopen(SessionKey),
    ResumeConversation(SessionKey),
    Reopened(SessionKey, CliWorkbenchTarget, bool, Result<CliWorkbenchSession, CliWorkbenchError>),
    CloseTab(SessionKey),
    Stop(SessionKey),
    Stopped(SessionKey, Result<CliWorkbenchSession, CliWorkbenchError>),
    Rename(SessionKey),
    ReplyInput(SessionKey, composer_context::Action),
    #[cfg(not(target_arch = "wasm32"))]
    ReplyVoice(SessionKey, desktop_chat_input::input_panel::voice_controls::Event),
    SendReply(SessionKey),
    Conversation(SessionKey, conversation::Action),
    Draft(String),
    Confirm,
    Dismiss,
    ShowDraft(SessionKey, String),
    CopyDraft(SessionKey, String),
    PasteDraft(SessionKey, String),
    ResolveDraft(SessionKey, String, CliWorkbenchDraftAction),
    DraftResolved(SessionKey, String, Result<CliWorkbenchMessage, CliWorkbenchError>),
    TerminalEvent(SessionKey, iced_term::Event),
    TerminalOutput(
        SessionKey,
        iced::widget::Id,
        u64,
        Result<CliWorkbenchTerminalOutput, CliWorkbenchError>,
    ),
    TerminalWritten(SessionKey, iced::widget::Id, Result<(), CliWorkbenchError>),
    Sent(SessionKey, String, Result<CliWorkbenchMessage, CliWorkbenchError>),
    TurnUpdated(SessionKey, String, Option<CliWorkbenchMessage>),
    Approve(SessionKey, String, PendingPermissionReplyDto),
    Approved(SessionKey, String, bool),
    Panel(String, u64, desktop_terminal::message::Message),
    GroupAgentsByProject(bool),
    ToggleProjectsSidebar,
    ResizeSidebarWidth(iced::widget::pane_grid::ResizeEvent),
    ResizeSidebarSections(iced::widget::pane_grid::ResizeEvent),
    NewLayout(String),
    DuplicateLayout(String, u64),
    SelectLayout(String, u64),
    MoveLayout(String, u64, u64),
    CloseLayout(String, u64),
    CloseLayouts(String, u64, TabCloseScope),
    OpenLayoutMenu(String, u64, iced::Point),
    CloseLayoutMenu(String),
    RenameLayout(String, u64, String),
    TerminalClipboard(SessionKey, u64, Option<String>),
}

impl std::fmt::Debug for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CLI workbench window action")
    }
}

pub(super) fn response(id: window::Id, scope_generation: u64, action: Action) -> Message {
    Message::CliWorkbench(Box::new(Event::Response(id, scope_generation, action)))
}

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    match event {
        Event::Recovery(event) => super::recovery::update(app, event),
        Event::Terminal(event) => update_surface(app, Surface::Terminal, *event, false)
            .map(|message| Surface::Terminal.route_message(message)),
        event => update_surface(app, Surface::Workbench, event, true),
    }
}

pub(in crate::app) fn open_resource(app: &mut App) -> Task<Message> {
    update_surface(app, Surface::Workbench, Event::Open { backend: None, native_app: None }, false)
}

fn update_surface(app: &mut App, surface: Surface, mut event: Event, navigate: bool) -> Task<Message> {
    use crate::app::Screen;
    use crate::app::workbench_projects;

    match &event {
        Event::Window(id, Action::Collaboration(_) | Action::PasteDraft(..) | Action::ResolveDraft(..))
            if app.main_window_id != Some(*id) || !surface.dialog_visible(app) =>
        {
            return Task::none();
        }
        Event::Response(id, _, Action::Collaboration(_)) if app.main_window_id != Some(*id) => {
            return Task::none();
        }
        _ => {}
    }
    match event {
        Event::Window(
            id,
            Action::ReplyInput(..) | Action::ReplyVoice(..) | Action::SendReply(_),
        ) if app.main_window_id != Some(id)
            || !surface.reply_visible(app)
            || matches!(surface.state(app).dialog, Some(Dialog::Collaboration(..)))
            || !current_scope(surface.state(app)) =>
        {
            return Task::none();
        }
        Event::Window(id, Action::ReplyInput(key, action)) => {
            return composer_context::update(app, surface, id, key, action);
        }
        Event::Response(id, generation, Action::ReplyInput(key, action)) => {
            let state = surface.state(app);
            if app.main_window_id == Some(id)
                && generation == state.scope_generation
                && current_scope(state)
            {
                return composer_context::update(app, surface, id, key, action);
            }
            return Task::none();
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::Window(_, Action::ReplyVoice(key, action)) => {
            return super::voice::update(app, surface, &key, action);
        }
        _ => {}
    }

    let navigation_target = match surface {
        Surface::Workbench => Some((Screen::CliWorkbench, TAB_ID, "我的工作台")),
        Surface::Terminal => None,
    };
    let embedded = surface == Surface::Terminal;
    let visible = surface.visible(app);
    let on_screen = surface.on_screen(app);
    let id = match (app.main_window_id, &event) {
        (Some(id), _) => id,
        (None, Event::Response(id, ..)) => *id,
        (None, _) => return Task::none(),
    };
    if !embedded
        && let Event::OpenProject(directory) = &event
        && let Some(rejection) = workbench_projects::project_switch_rejection(app, directory)
    {
        return rejection;
    }
    if navigate && let Some((screen, tab_id, title)) = navigation_target
        && matches!(&event, Event::Open { .. } | Event::OpenProject(_))
    {
        let navigation = &mut app.navigation_tabs;
        if !navigation.open_tabs.iter().any(|tab| tab.id == tab_id) {
            navigation.open_tabs.push(desktop_navigation::components::top_bar::types::AppTab {
                id: tab_id.into(),
                title: title.into(),
                screen,
                project_path: None,
            });
        }
        navigation.active_tab_id = Some(tab_id.into());
        navigation.screen = screen;
        app.navigation_panels.show_system_settings = false;
    }
    let open_ssh = matches!(&event, Event::OpenSsh);
    let terminal_directory =
        if embedded { app.terminal_project_path().map(str::to_owned) } else { None };
    let terminal_directory = terminal_directory.as_deref();
    let terminal_group = app.terminal.active_group();
    // Background polling may read output but cannot focus a terminal, flush
    // pending input, or deliver a clipboard result to an inactive pane.
    let visible_groups: Vec<_> = if matches!(&event, Event::Tick | Event::TerminalTick) {
        surface.poll_groups(app).collect()
    } else {
        surface.visible_groups(app).collect()
    };
    let terminal_tick = matches!(&event, Event::TerminalTick);
    let terminal_visible = visible && (!embedded || visible_groups.contains(&terminal_group));
    let theme = (terminal_tick && on_screen && !visible_groups.is_empty()).then(|| app.theme());
    if let Event::Response(
        _,
        _,
        Action::ProjectsLoaded(_, _, Ok((snapshot, _)))
        | Action::SessionsLoaded(_, _, Ok(snapshot)),
    ) = &mut event
        && let Some(removed) = app.workbench_projects.active_removed()
    {
        snapshot.projects.retain(|project| !removed.contains(&project.directory));
    }
    if matches!(&event, Event::Window(_, Action::Confirm | Action::Dismiss | Action::PickEmployee))
        && crate::app::digital_employees::chat_picker::is_open(app)
    {
        return Task::none();
    }
    let state = match surface {
        Surface::Workbench => &mut app.cli_workbench,
        Surface::Terminal => &mut app.terminal_ssh,
    };
    if embedded {
        if (on_screen && matches!(&event, Event::Tick)) || (visible && open_ssh) {
            let scope_changed = bind_scope(state);
            let project_changed = state.terminal_project_changed(terminal_directory);
            if project_changed {
                state.terminal_directory = terminal_directory.map(str::to_owned);
                state.selected = None;
                state.dialog = None;
            }
            if open_ssh {
                ssh::show(state);
            }
            if scope_changed || project_changed || open_ssh {
                app.main_windows.request_redraw(id);
                return reload_projects(state, id);
            }
        }
        if matches!(&event, Event::Open { .. } | Event::OpenProject(_) | Event::OpenSsh)
            || (matches!(&event, Event::Window(..))
                && state.terminal_project_changed(terminal_directory))
        {
            return Task::none();
        }
    }
    let open = match &event {
        Event::Open { backend, native_app } => Some((backend.clone(), native_app.clone(), None)),
        Event::OpenProject(directory) => Some((None, None, Some(directory.clone()))),
        _ => None,
    };
    if let Some((backend, native_app, directory)) = open {
        let linked = app.workbench_projects.linked_directory().map(str::to_owned);
        let explicit = directory.clone();
        let directory = directory.or(linked);
        bind_scope(state);
        state.backend = backend;
        state.native_app = native_app;
        state.require_preferred_project = directory.is_some();
        if let Some(directory) = directory.as_deref() {
            state.selected = state
                .projects
                .iter()
                .find(|(_, project)| project.directory == directory)
                .map(|(id, _)| id.clone());
        }
        state.preferred_directory = if directory.is_none()
            && state.selected.is_none()
            && state.workspace.selected().is_none()
        {
            app.navigation_tabs.project_path.clone()
        } else {
            directory
        };
        state.default_shell_pending = true;
        state.dialog = None;
        state.agent_menu = None;
        state.agents.clear();
        state.agents_epoch += 1;
        state.agents_loading = false;
        state.error = None;
        let reload = reload_projects(state, id);
        return if let Some(directory) = explicit {
            Task::batch([reload, workbench_projects::link_project(app, &directory)])
        } else {
            reload
        };
    }

    if terminal_tick {
        return theme.map_or_else(Task::none, |theme| {
            super::terminal::tick(state, id, &theme, &visible_groups, terminal_visible)
        });
    }

    if let Event::Response(source, generation, Action::Sent(key, request, result)) = event {
        if generation == state.scope_generation
            && current_scope(state)
            && state.tab_mut(&key).is_some_and(|tab| {
                tab.turns
                    .iter()
                    .any(|turn| turn.request == request && turn.submitting == Some(source))
            })
        {
            state.epoch += 1;
            return update_turn(state, id, key, request, result, true);
        }
        return Task::none();
    }
    if let Event::Response(_, generation, Action::TurnUpdated(key, request, snapshot)) = event {
        if generation != state.scope_generation || !current_scope(state) {
            return Task::none();
        }
        let Some(turn) = state.tab_mut(&key).and_then(|tab| {
            tab.turns.iter_mut().find(|turn| turn.request == request && turn.subscribing)
        }) else {
            return Task::none();
        };
        turn.subscribing = false;
        return snapshot.map_or_else(Task::none, |snapshot| {
            update_turn(state, id, key, request, Ok(snapshot), false)
        });
    }
    if matches!(&event, Event::Response(_, generation, _) if *generation != state.scope_generation)
    {
        return Task::none();
    }
    let window_action = matches!(&event, Event::Window(..));
    match event {
        Event::Tick if on_screen => {
            if bind_scope(state)
                || (!state.discovering
                    && matches!(state.error, Some("无法读取工作台项目" | "工作台与网关断开连接")))
            {
                app.main_windows.request_redraw(id);
                return reload_projects(state, id);
            }
            state.checkpoint_layout();
            Task::batch([
                refresh_sessions(state, id, false),
                start_default_shell(state, id, visible),
                conversation::refresh_visible(state, id, &visible_groups),
                super::native::refresh_visible(state, id, &visible_groups),
            ])
        }
        Event::Window(_, _) if !visible => Task::none(),
        Event::Window(source, _) if source != id => Task::none(),
        Event::Window(_, Action::PickEmployee) => {
            crate::app::digital_employees::chat_picker::open_workbench(app, surface)
        }
        Event::Window(_, Action::ToggleProjectsSidebar) if surface == Surface::Workbench => {
            let collapsed = !state.sidebar_layout.collapsed();
            state.sidebar_layout.set_collapsed(collapsed);
            app.save_desktop_preference(WORKBENCH_SIDEBAR_COLLAPSED, collapsed.into())
        }
        Event::Window(_, action) | Event::Response(_, _, action) => {
            if matches!(
                &action,
                Action::Panel(
                    _,
                    _,
                    desktop_terminal::message::Message::Terminal(
                        desktop_terminal::message::TerminalMessage::PasteDroppedPaths(..)
                    )
                )
            ) {
                app.file_tree_interaction.clear_drag();
            }
            if matches!(&action, Action::OpenAgentMenu(..)) {
                app.workbench_projects.close_menu(crate::app::project_order::ProjectList::Page(
                    super::super::Screen::CliWorkbench,
                ));
            }
            if !matches!(
                &action,
                Action::Draft(_)
                    | Action::ResizeSidebarWidth(_)
                    | Action::ResizeSidebarSections(_)
                    | Action::TerminalOutput(..)
                    | Action::TerminalWritten(..)
                    | Action::TerminalEvent(..)
            ) && bind_scope(state)
            {
                app.main_windows.request_redraw(id);
                return reload_projects(state, id);
            }
            if !terminal_visible
                && matches!(
                    &action,
                    Action::TerminalEvent(..) | Action::Reopen(_) | Action::ResumeConversation(_)
                )
            {
                return Task::none();
            }
            let visible = match &action {
                Action::TerminalOutput(key, ..)
                | Action::TerminalWritten(key, ..)
                | Action::TerminalClipboard(key, ..)
                    if embedded =>
                {
                    visible
                        && state.selected_project().is_some_and(|(id, project)| {
                            key.project == id
                                && project.tabs.get(&key.session).is_some_and(|tab| {
                                    visible_groups.iter().any(|&group| {
                                        project
                                            .layout_panes(group)
                                            .is_some_and(|panes| panes.is_visible_tab(tab.view_id))
                                    })
                                })
                        })
                }
                Action::TerminalOutput(..)
                | Action::TerminalWritten(..)
                | Action::TerminalClipboard(..) => terminal_visible,
                _ => {
                    visible
                        && (!embedded || state.terminal_directory.as_deref() == terminal_directory)
                }
            };
            if embedded
                && matches!(
                    &action,
                    Action::Start(..)
                        | Action::Panel(..)
                        | Action::ShowLocalTerminal
                        | Action::NewLocalShell
                )
                && (!visible
                    || state.terminal_ssh_project(terminal_directory, terminal_group).is_none())
            {
                return Task::none();
            }
            if embedded && matches!(&action, Action::NewLocalShell) {
                let switch = update_window(state, id, Action::ShowLocalTerminal, visible);
                let add = crate::app::message::terminal::update(
                    app,
                    desktop_terminal::message::TerminalMessage::Add,
                );
                return Task::batch([switch, add]);
            }
            let show_start_error = embedded
                && visible
                && matches!(
                    &action,
                    Action::Started(..) | Action::TabDuplicated(..) | Action::LayoutDuplicated(..)
                );
            let close_dialog = matches!(&action, Action::Dismiss | Action::Confirm);
            let sync_group = embedded
                && matches!(
                    &action,
                    Action::ProjectsLoaded(..)
                        | Action::SessionsLoaded(..)
                        | Action::LegacySessionsLoaded(..)
                );
            let directory = if !embedded && window_action {
                let project = match &action {
                    Action::SelectProject(project) => state.projects.get(project),
                    Action::SelectSession(key) if state.selected.as_ref() != Some(&key.project) => {
                        state
                            .projects
                            .get(&key.project)
                            .filter(|project| project.tabs.contains_key(&key.session))
                    }
                    Action::DuplicateAgent(key)
                        if state.selected.as_ref() != Some(&key.project)
                            && state
                                .agent_menu
                                .as_ref()
                                .is_some_and(|(target, _)| target == key) =>
                    {
                        state.projects.get(&key.project).filter(|project| {
                            project.tabs.get(&key.session).is_some_and(|tab| {
                                can_duplicate_agent(state, &key.project, project, tab)
                            })
                        })
                    }
                    Action::ShowDraft(key, request)
                        if state.selected.as_ref() != Some(&key.project)
                            && draft_text(state, key, request).is_some() =>
                    {
                        state.projects.get(&key.project)
                    }
                    _ => None,
                };
                project.map(|project| project.directory.clone())
            } else {
                None
            };
            if let Some(directory) = directory {
                if let Some(rejection) =
                    workbench_projects::project_switch_rejection(app, &directory)
                {
                    return rejection;
                }
                let task = update_window(&mut app.cli_workbench, id, action, visible);
                app.cli_workbench.close_stale_agent_menu();
                return Task::batch([task, workbench_projects::link_project(app, &directory)]);
            }
            let launch_epoch = state.agent_launch_epoch;
            let mut changed = false;
            let mut task = update_window_inner(state, id, action, visible, &mut changed);
            if changed && visible {
                app.main_windows.request_redraw(id);
            }
            state.close_stale_agent_menu();
            let pending_goto = state.pending_preview_goto.take();
            let pending_save = state.pending_launch_preference_save.take();
            let open_employee_picker =
                state.agent_launch_epoch != launch_epoch && state.employee_launch().is_some();
            if sync_group {
                state.sync_terminal_group(terminal_directory, &app.terminal, None);
            }
            let start_error = show_start_error.then_some(state.error).flatten();
            let focus_local_terminal = embedded
                && visible
                && (close_dialog || terminal_visible)
                && state.dialog.is_none()
                && !state.terminal_ssh_visible(terminal_directory, terminal_group);
            if let Some(goto) = pending_goto {
                app.preview_state.pending_preview_goto = Some(goto);
            }
            if let Some((scope, prefs, persist_remote)) = pending_save {
                app.cli_workbench.set_launch_preferences(scope.clone(), prefs.clone());
                app.terminal_ssh.set_launch_preferences(scope, prefs.clone());
                if persist_remote {
                    task = Task::batch([
                        task,
                        app.save_desktop_preference(
                            gateway_desktop_settings::WORKBENCH_AGENT_LAUNCH_PREF_KEY,
                            serde_json::json!(prefs),
                        ),
                    ]);
                }
            }
            if open_employee_picker {
                return Task::batch([
                    task,
                    crate::app::digital_employees::chat_picker::open_workbench(app, surface),
                ]);
            }
            if let Some(error) = start_error {
                return Task::batch([
                    task,
                    app.show_localized_toast(crate::app::state::ToastKind::Error, error, vec![]),
                ]);
            }
            if focus_local_terminal {
                return Task::batch([
                    task,
                    crate::app::message::terminal::event::focus_active_terminal(app),
                ]);
            }
            task
        }
        _ => Task::none(),
    }
}

pub(in crate::app) fn select_directory(app: &mut App, directory: &str) -> Task<Message> {
    let Some(id) = app.main_window_id else { return Task::none() };
    let state = &mut app.cli_workbench;
    bind_scope(state);
    if state.preferred_directory.as_deref() == Some(directory)
        || state.selected_project().is_some_and(|(_, project)| project.directory == directory)
    {
        return Task::none();
    }

    let project = state
        .projects
        .iter()
        .find(|(_, project)| project.directory == directory)
        .map(|(id, _)| id.clone());
    let visible = app.navigation_tabs.screen == crate::app::Screen::CliWorkbench;
    if !state.discovering
        && let Some(project) = project.as_ref()
    {
        return update_window(state, id, Action::SelectProject(project.clone()), visible);
    }

    state.selected = project;
    state.preferred_directory = Some(directory.to_owned());
    state.require_preferred_project = true;
    state.default_shell_pending = true;
    state.dialog = None;
    state.agent_menu = None;
    state.agents.clear();
    state.agents_epoch += 1;
    state.agents_loading = false;
    reload_projects(state, id)
}

pub(super) fn current_scope(state: &Workbench) -> bool {
    state.scope.as_ref() == Some(&Scope(super::super::config::gateway_client_endpoint()))
}

pub(super) fn bind_scope(state: &mut Workbench) -> bool {
    let scope = Scope(super::super::config::gateway_client_endpoint());
    if state.scope.as_ref() == Some(&scope) && state.client.is_some() {
        return false;
    }
    state.checkpoint_layout();
    state.workspace = super::workspace::Store::open(&scope.0, state.surface);
    let collapsed = state.sidebar_layout.collapsed();
    state.sidebar_layout = super::SidebarLayout::default();
    state.sidebar_layout.set_collapsed(collapsed);
    state.workspace.restore_sidebar(&mut state.sidebar_layout);
    state.client = GatewayClient::new(scope.0.clone()).ok();
    state.employee_credential = None;
    state.starting_employee = None;
    state.scope = Some(scope);
    state.terminal_available = false;
    state.ssh = ssh::State::default();
    state.native_apps.clear();
    state.legacy_native_catalog = false;
    state.scope_generation += 1;
    state.collaboration = Default::default();
    state.projects.clear();
    state.legacy_projects = false;
    state.legacy_poll_cursor = 0;
    state.selected = None;
    state.preferred_directory = None;
    state.require_preferred_project = false;
    state.agents.clear();
    state.dialog = None;
    state.agent_menu = None;
    state.refreshing = false;
    state.details_refreshing = false;
    state.discovering = false;
    state.starting = false;
    state.default_shell_pending = false;
    state.recovery_discovering = false;
    state.agents_loading = false;
    state.epoch += 1;
    state.agents_epoch += 1;
    true
}

pub(super) fn client(state: &Workbench) -> Option<GatewayClient> {
    state.client.clone()
}

fn session_client(state: &Workbench, key: &SessionKey) -> Option<GatewayClient> {
    let target = &state.projects.get(&key.project)?.tabs.get(&key.session)?.session.target;
    Some(for_target(client(state)?, state, target))
}

fn for_target(
    client: GatewayClient,
    state: &Workbench,
    target: &CliWorkbenchTarget,
) -> GatewayClient {
    if employee_target(target) {
        client.with_workbench_employee(state.employee_credential.clone())
    } else {
        client
    }
}

pub(super) fn reload_projects(state: &mut Workbench, id: window::Id) -> Task<Message> {
    let preferred = if state.surface == Surface::Terminal {
        state.terminal_directory.clone()
    } else {
        state.preferred_directory.clone()
    };
    bind_scope(state);
    state.preferred_directory.clone_from(&preferred);
    state.discovering = true;
    state.projects_epoch += 1;
    let epoch = state.projects_epoch;
    let session_epoch = state.epoch;
    let generation = state.scope_generation;
    state.error = None;
    let client = client(state);
    let catalog_client = client.clone().filter(|client| client.endpoint().is_loopback());
    let catalog = catalog_client.map_or_else(Task::none, |client| {
        Task::perform(
            async move { client.cli_workbench_terminal_catalog().await.map_err(|error| error.code) },
            move |catalog| response(id, generation, Action::NativeAppsLoaded(epoch, catalog)),
        )
    });
    let employee = state.employee_credential.clone();
    let projects = Task::perform(
        async move {
            let client = client.ok_or(Code::Disconnected)?.with_workbench_employee(employee);
            match client.cli_workbench_projects(preferred.as_deref()).await {
                Ok(snapshot) => Ok((snapshot, false)),
                Err(error) if error.code == Code::NotFound => {
                    legacy_projects(&client, preferred).await.map(|snapshot| (snapshot, true))
                }
                Err(error) => Err(error.code),
            }
        },
        move |result| {
            response(id, generation, Action::ProjectsLoaded(epoch, session_epoch, result))
        },
    );
    let ssh = ssh::load(state, id);
    Task::batch([catalog, projects, ssh])
}

async fn legacy_projects(
    client: &GatewayClient,
    preferred: Option<String>,
) -> Result<CliWorkbenchProjects, Code> {
    let project_client = gateway_project::GatewayProjectClient::new(client.transport().clone());
    let scope = client.endpoint().tenant_scope();
    let mut projects: Vec<_> = project_client
        .project_list_all(scope)
        .await
        .map_err(|_| Code::GatewayFailure)?
        .into_iter()
        .map(|project| vw_api_types::cli_workbench::CliWorkbenchProject {
            id: project.id.as_ref().to_owned(),
            name: project.name,
            directory: project.directory,
            sessions: Vec::new(),
        })
        .collect();
    let mut preferred_project = None;
    if let Some(directory) = preferred {
        preferred_project = projects
            .iter()
            .find(|project| project.directory == directory)
            .map(|project| project.id.clone());
        if preferred_project.is_none()
            && let Ok(result) = project_client
                .project_resolve(
                    scope,
                    &ResolveProjectRequest { directory, create_if_missing: false },
                )
                .await
        {
            let id = result.project.id.as_ref().to_owned();
            if !projects.iter().any(|project| project.id == id) {
                projects.push(vw_api_types::cli_workbench::CliWorkbenchProject {
                    id: id.clone(),
                    name: result.project.name,
                    directory: result.project.directory,
                    sessions: Vec::new(),
                });
            }
            preferred_project = Some(id);
        }
    }
    let terminal_available = client.endpoint().is_loopback()
        && client.cli_workbench_terminal_capability().await.is_ok_and(|value| value.available);
    Ok(CliWorkbenchProjects { projects, preferred_project, terminal_available })
}

fn load_agents(state: &mut Workbench, id: window::Id) -> Task<Message> {
    state.agents_epoch += 1;
    let epoch = state.agents_epoch;
    let generation = state.scope_generation;
    state.agents.clear();
    let Some(project) = state.selected.as_ref().and_then(|id| state.projects.get(id)) else {
        state.agents_loading = false;
        return Task::none();
    };
    state.agents_loading = true;
    let directory = project.directory.clone();
    let backend_filter = state.backend.clone();
    let client = client(state);
    Task::perform(
        async move {
            let client = client.ok_or(())?;
            load_agent_profiles(client, Some(&directory), backend_filter.as_slice()).await
        },
        move |result| response(id, generation, Action::AgentsLoaded(epoch, result)),
    )
}

pub(crate) async fn load_agent_profiles(
    client: GatewayClient,
    directory: Option<&str>,
    backend_filter: &[String],
) -> Result<Vec<Agent>, ()> {
    let config = gateway_config::GatewayConfigClient::new(client.transport().clone());
    let profiles = config.agent_profiles(directory, false).await.map_err(|_| ())?;
    let mut agents: Vec<Agent> = serde_json::from_value(profiles).map_err(|_| ())?;
    if !backend_filter.is_empty() {
        agents.retain(|agent| {
            agent.matching_backend(None).is_some_and(|id| backend_filter.iter().any(|b| b == id))
        });
    }
    let backends: HashSet<_> = agents
        .iter()
        .filter(|agent| agent.key != EMPLOYEE_CHAT_PROFILE)
        .filter_map(|agent| agent.matching_backend(None))
        .map(str::to_owned)
        .collect();
    let results = stream::iter(backends)
        .map(|backend| {
            let client = client.clone();
            async move {
                let capabilities = client.acp_model_source_capabilities(&backend).await?;
                Ok::<_, String>((backend, capabilities.model_source_capabilities))
            }
        })
        .buffer_unordered(6)
        .collect::<Vec<_>>()
        .await;
    agents.retain_mut(|agent| {
        let Some(backend) = agent.matching_backend(None) else {
            return false;
        };
        if agent.key == EMPLOYEE_CHAT_PROFILE {
            return backend == "employee-acp";
        }
        let Some((_, sources)) =
            results.iter().filter_map(|entry| entry.as_ref().ok()).find(|(key, _)| key == backend)
        else {
            return false;
        };
        agent.sources.clone_from(sources);
        agent.supports(AcpModelSource::CliLocal) || agent.supports(AcpModelSource::SessionModel)
    });
    if agents.is_empty() && results.iter().any(Result::is_err) {
        return Err(());
    }
    agents.sort_by(|left, right| left.label().cmp(right.label()).then(left.key.cmp(&right.key)));
    Ok(agents)
}

pub(super) async fn workbench_request<T>(
    wait_ms: u64,
    request: impl std::future::Future<Output = Result<T, CliWorkbenchError>>,
) -> Result<T, CliWorkbenchError> {
    tokio::time::timeout(std::time::Duration::from_millis(wait_ms + 5_000), request).await.map_err(
        |_| CliWorkbenchError {
            code: Code::TimedOut,
            message: "workbench request timed out".into(),
        },
    )?
}

pub(super) fn transient_gateway_error(code: Code) -> bool {
    matches!(
        code,
        Code::Busy | Code::Unavailable | Code::Disconnected | Code::TimedOut | Code::GatewayFailure
    )
}

impl Project {
    fn session_refresh_failed(&mut self, code: Code) -> bool {
        // A failed listing must not stop an attached PTY from polling its own endpoint.
        if transient_gateway_error(code)
            && self.tabs.values().any(|tab| {
                tab.session.state == Process::Running
                    && !tab.missing
                    && tab.terminal.view.is_some()
                    && !tab.terminal.finished
            })
        {
            return false;
        }
        let changed = !self.disconnected;
        self.disconnected = true;
        changed
    }
}

fn refresh_sessions(state: &mut Workbench, id: window::Id, all_projects: bool) -> Task<Message> {
    if state.refreshing || state.discovering {
        return Task::none();
    }
    let Some(client) = client(state) else { return Task::none() };
    let client = client.with_workbench_employee(state.employee_credential.clone());
    let epoch = state.epoch;
    let projects_epoch = state.projects_epoch;
    let generation = state.scope_generation;
    if state.legacy_projects {
        let projects = legacy_refresh_targets(state, all_projects);
        if projects.is_empty() {
            return Task::none();
        }
        state.refreshing = true;
        return Task::perform(
            async move {
                stream::iter(projects)
                    .map(|project| {
                        let client = client.clone();
                        async move {
                            let sessions =
                                workbench_request(0, client.cli_workbench_list(&project)).await;
                            (project, sessions)
                        }
                    })
                    .buffer_unordered(6)
                    .collect::<Vec<_>>()
                    .await
            },
            move |result| {
                response(
                    id,
                    generation,
                    Action::LegacySessionsLoaded(epoch, projects_epoch, result),
                )
            },
        );
    }
    state.refreshing = true;
    Task::perform(
        async move {
            workbench_request(0, client.cli_workbench_projects(None))
                .await
                .map_err(|error| error.code)
        },
        move |result| {
            response(id, generation, Action::SessionsLoaded(epoch, projects_epoch, result))
        },
    )
}

pub(super) fn legacy_refresh_targets(state: &mut Workbench, all_projects: bool) -> Vec<String> {
    if all_projects {
        return state.projects.keys().cloned().collect();
    }
    let candidates: Vec<_> =
        state.projects.keys().filter(|id| state.selected.as_ref() != Some(*id)).collect();
    let mut targets: Vec<_> = state.selected.iter().cloned().collect();
    if !candidates.is_empty() {
        let count = candidates.len().min(6 - targets.len());
        let offset = state.legacy_poll_cursor % candidates.len();
        targets.extend(
            (0..count).map(|step| candidates[(offset + step) % candidates.len()].to_owned()),
        );
        state.legacy_poll_cursor = (offset + count) % candidates.len();
    }
    targets
}

fn refresh_details(state: &mut Workbench, id: window::Id) -> Task<Message> {
    if state.details_refreshing {
        return Task::none();
    }
    let Some(client) = client(state) else { return Task::none() };
    let mut projects = Vec::new();
    for (project_id, project) in &state.projects {
        if project.disconnected {
            continue;
        }
        let mut waiting = HashMap::new();
        let mut drafts = false;
        let mut requests = Vec::new();
        for (session_id, tab) in &project.tabs {
            if tab.missing {
                continue;
            }
            if tab.session.state == Process::WaitingForApproval {
                waiting
                    .entry(tab.session.directory.clone())
                    .or_insert_with(HashSet::new)
                    .insert(session_id.clone());
            }
            drafts |= state.terminal_available
                && tab.session.capabilities.delivery
                    == vw_api_types::cli_workbench::CliWorkbenchDeliveryCapability::Draft;
            requests.extend(
                tab.turns
                    .iter()
                    .filter(|turn| turn.recover && turn.submitting.is_none() && !turn.subscribing)
                    .map(|turn| {
                        (
                            session_id.clone(),
                            turn.request.clone(),
                            employee_target(&tab.session.target),
                        )
                    }),
            );
        }
        if drafts || !waiting.is_empty() || !requests.is_empty() {
            projects.push((project_id.clone(), waiting, drafts, requests));
        }
    }
    if projects.is_empty() {
        return Task::none();
    }
    let employee = state.employee_credential.clone();
    state.details_refreshing = true;
    let epoch = state.epoch;
    let generation = state.scope_generation;
    Task::perform(
        async move {
            stream::iter(projects)
                .map(|(project, waiting, drafts, requests)| {
                    project_details(
                        client.clone(),
                        project,
                        waiting,
                        drafts,
                        requests,
                        employee.clone(),
                    )
                })
                .buffer_unordered(6)
                .collect::<Vec<_>>()
                .await
        },
        move |updates| response(id, generation, Action::SessionDetailsLoaded(epoch, updates)),
    )
}

async fn project_details(
    client: GatewayClient,
    project: String,
    waiting: HashMap<String, HashSet<String>>,
    include_drafts: bool,
    requests: Vec<(String, String, bool)>,
    employee: Option<gateway_shiju_account::ShijuCredential>,
) -> ProjectUpdate {
    let drafts =
        if include_drafts { client.cli_workbench_drafts(&project).await.ok() } else { None };
    let mut approvals = HashMap::new();
    let mut approval_error = false;
    let interaction = GatewayInteractionClient::new(client.transport().clone());
    let mut responses = stream::iter(waiting)
        .map(|(directory, sessions)| {
            let interaction = interaction.clone();
            async move { (sessions, interaction.permission_list(Some(&directory)).await) }
        })
        .buffer_unordered(4);
    while let Some((sessions, result)) = responses.next().await {
        match result {
            Ok(requests) => {
                for request in requests {
                    if sessions.contains(&request.session_id) {
                        approvals.entry(request.session_id.clone()).or_insert(request);
                    }
                }
            }
            Err(_) => approval_error = true,
        }
    }
    let turns = stream::iter(requests)
        .map(|(session, request, is_employee)| {
            let client = if is_employee {
                client.clone().with_workbench_employee(employee.clone())
            } else {
                client.clone()
            };
            let project = project.clone();
            async move {
                let result = client.cli_workbench_receive(&project, &session, &request).await;
                (SessionKey { project, session }, request, result)
            }
        })
        .buffer_unordered(4)
        .collect()
        .await;
    ProjectUpdate { project, approvals, approval_error, drafts, turns }
}

pub(super) fn apply_projects(
    state: &mut Workbench,
    snapshot: CliWorkbenchProjects,
    apply_sessions: bool,
) -> bool {
    let known: HashSet<_> = snapshot.projects.iter().map(|project| project.id.as_str()).collect();
    let previous_count = state.projects.len();
    state.projects.retain(|id, _| known.contains(id.as_str()));
    let mut changed = previous_count != state.projects.len()
        || state.projects.len() != known.len()
        || state.terminal_available != snapshot.terminal_available;
    for project in snapshot.projects {
        let entry = state
            .projects
            .entry(project.id.clone())
            .or_insert_with(|| Project::new(project.name.clone(), project.directory.clone()));
        changed |= entry.name != project.name || entry.directory != project.directory;
        entry.name = project.name;
        entry.directory = project.directory;
        if apply_sessions {
            let sessions = project
                .sessions
                .into_iter()
                .filter(|session| {
                    projected_session(state.surface, &state.workspace, &project.id, entry, session)
                })
                .collect();
            changed |= state.workspace.merge_sessions(&project.id, entry, sessions);
            changed |= entry.disconnected;
            entry.disconnected = false;
            if !entry.tabs.values().any(|tab| tab.session.state == Process::WaitingForApproval) {
                changed |= entry.approval_error;
                entry.approval_error = false;
            }
        } else if state.surface == Surface::Terminal {
            state.workspace.restore_project(&project.id, entry);
        }
    }
    let previous = state.selected.clone();
    state.selected = snapshot
        .preferred_project
        .filter(|id| state.projects.contains_key(id))
        .or_else(|| state.selected.take().filter(|id| state.projects.contains_key(id)))
        .or_else(|| {
            if state.surface == Surface::Terminal || state.require_preferred_project {
                return None;
            }
            state
                .workspace
                .selected()
                .filter(|id| state.projects.contains_key(*id))
                .map(str::to_owned)
        });
    state.terminal_available = snapshot.terminal_available;
    changed || previous != state.selected
}

fn projected_session(
    surface: Surface,
    workspace: &super::workspace::Store,
    project_id: &str,
    project: &Project,
    session: &CliWorkbenchSession,
) -> bool {
    surface.includes_session(session)
        && (surface != Surface::Terminal
            || (session.project_id == project_id
                && (matches!(session.target, CliWorkbenchTarget::Ssh { .. })
                    || workspace.tracks_session(project_id, project, &session.id))))
}

fn apply_projects_updates(
    state: &mut Workbench,
    id: window::Id,
    batch: Vec<ProjectUpdate>,
    changed: &mut bool,
) -> Task<Message> {
    let mut tasks = Vec::new();
    for update in batch {
        let Some(project) = state.projects.get_mut(&update.project) else { continue };
        for (id, tab) in &mut project.tabs {
            if tab.session.state == Process::WaitingForApproval {
                *changed |= tab.approval.as_ref() != update.approvals.get(id);
                tab.approval = update.approvals.get(id).cloned();
            }
        }
        *changed |= project.approval_error != update.approval_error;
        project.approval_error = update.approval_error;
        if let Some(drafts) = update.drafts {
            let mut by_session = HashMap::<String, Vec<_>>::new();
            for draft in drafts {
                by_session.entry(draft.id.target_session_id.clone()).or_default().push(draft);
            }
            for (session, tab) in &mut project.tabs {
                let next = by_session.remove(session).unwrap_or_default();
                if tab.drafts.len() != next.len()
                    || tab.drafts.iter().zip(&next).any(|(a, b)| a.id != b.id || a.text != b.text)
                {
                    tab.drafts = next;
                    *changed = true;
                }
            }
        }
        for (key, request, result) in update.turns {
            *changed = true;
            tasks.push(update_turn(state, id, key, request, result, false));
        }
    }
    Task::batch(tasks)
}

fn automatic_recovery_after_session_sync(state: &Workbench) -> Task<Message> {
    if !cfg!(target_os = "macos")
        || !client(state).is_some_and(|client| client.endpoint().is_loopback())
    {
        return Task::none();
    }
    let tasks: Vec<_> = state
        .projects
        .iter()
        .filter(|(_, project)| {
            !project.disconnected
                && !project.recovery_pending
                && project.tabs.values().any(|tab| {
                    tab.missing
                        && tab.recovery.as_ref().is_some_and(|record| {
                            matches!(
                                record.status,
                                CliWorkbenchRecoveryStatus::Attached
                                    | CliWorkbenchRecoveryStatus::Starting
                                    | CliWorkbenchRecoveryStatus::Reopened
                            )
                        })
                })
        })
        .map(|(project_id, _)| {
            Task::done(Message::CliWorkbench(Box::new(Event::Recovery(super::recovery::Event::Command(
                state.surface,
                state.scope_generation,
                project_id.clone(),
                CliWorkbenchRecoveryAction::Automatic,
            )))))
        })
        .collect();
    if tasks.is_empty() { Task::none() } else { Task::batch(tasks) }
}

pub(super) fn update_window(
    state: &mut Workbench,
    id: window::Id,
    action: Action,
    visible: bool,
) -> Task<Message> {
    update_window_inner(state, id, action, visible, &mut false)
}

fn update_window_inner(
    state: &mut Workbench,
    id: window::Id,
    action: Action,
    visible: bool,
    changed: &mut bool,
) -> Task<Message> {
    match action {
        Action::Collaboration(action) => {
            return super::collaboration::update(state, id, action, visible);
        }
        Action::Ssh(action) => return ssh::update(state, id, action),
        Action::Refresh if !state.discovering => return reload_projects(state, id),
        Action::RefreshAgentStatus => return refresh_sessions(state, id, true),
        Action::ProjectsLoaded(epoch, session_epoch, result) if epoch == state.projects_epoch => {
            state.discovering = false;
            match result {
                Ok((mut snapshot, legacy)) => {
                    if state.require_preferred_project {
                        let directory = state.preferred_directory.as_deref();
                        snapshot.preferred_project = snapshot
                            .projects
                            .iter()
                            .find(|project| Some(project.directory.as_str()) == directory)
                            .map(|project| project.id.clone());
                        if snapshot.preferred_project.is_some() {
                            state.require_preferred_project = false;
                        } else {
                            state.selected = None;
                            state.error = Some(SWITCHER_PROJECT_MISSING);
                        }
                    } else if state.preferred_directory.is_none() {
                        snapshot.preferred_project = None;
                    }
                    if !state.require_preferred_project {
                        state.preferred_directory = None;
                    }
                    if state.surface == Surface::Terminal {
                        state.selected = None;
                    }
                    state.legacy_projects = legacy;
                    state.legacy_poll_cursor = 0;
                    let apply_sessions = !legacy && session_epoch == state.epoch;
                    apply_projects(state, snapshot, apply_sessions);
                    let shell = if apply_sessions {
                        start_default_shell(state, id, visible)
                    } else {
                        Task::none()
                    };
                    let sessions = if legacy {
                        refresh_sessions(state, id, false)
                    } else {
                        refresh_details(state, id)
                    };
                    let recover = if apply_sessions {
                        automatic_recovery_after_session_sync(state)
                    } else {
                        Task::none()
                    };
                    return Task::batch([load_agents(state, id), sessions, shell, recover]);
                }
                Err(code @ (Code::Unauthorized | Code::Disconnected)) => {
                    state.error = Some(error_label(code))
                }
                Err(_) => state.error = Some("无法读取工作台项目"),
            }
        }
        Action::NativeAppsLoaded(epoch, catalog) if epoch == state.projects_epoch => {
            state.legacy_native_catalog = matches!(&catalog, Err(Code::NotFound));
            state.native_apps = catalog.map_or_else(|_| Vec::new(), |catalog| catalog.native_apps);
        }
        Action::SessionsLoaded(epoch, projects_epoch, result) => {
            state.refreshing = false;
            if epoch == state.epoch && projects_epoch == state.projects_epoch {
                match result {
                    Ok(snapshot) => {
                        *changed |= apply_projects(state, snapshot, true);
                        return Task::batch([
                            refresh_details(state, id),
                            start_default_shell(state, id, visible),
                            automatic_recovery_after_session_sync(state),
                        ]);
                    }
                    Err(code) => {
                        for project in state.projects.values_mut() {
                            *changed |= project.session_refresh_failed(code);
                        }
                    }
                }
            }
        }
        Action::LegacySessionsLoaded(epoch, projects_epoch, updates) => {
            state.refreshing = false;
            if state.legacy_projects
                && epoch == state.epoch
                && projects_epoch == state.projects_epoch
            {
                for (id, result) in updates {
                    let Some(project) = state.projects.get_mut(&id) else { continue };
                    match result {
                        Ok(sessions) => {
                            let sessions = sessions
                                .into_iter()
                                .filter(|session| {
                                    projected_session(
                                        state.surface,
                                        &state.workspace,
                                        &id,
                                        project,
                                        session,
                                    )
                                })
                                .collect();
                            *changed |= state.workspace.merge_sessions(&id, project, sessions);
                            *changed |= project.disconnected;
                            project.disconnected = false;
                            if state.selected.as_ref() == Some(&id)
                                && state.error == Some("当前网关未提供工作台会话接口，请更新网关")
                            {
                                *changed = true;
                                state.error = None;
                            }
                        }
                        Err(error) => {
                            *changed |= project.session_refresh_failed(error.code);
                            if state.selected.as_ref() == Some(&id) && error.code == Code::NotFound
                            {
                                let message = "当前网关未提供工作台会话接口，请更新网关";
                                *changed |= state.error != Some(message);
                                state.error = Some(message);
                            }
                        }
                    }
                }
                return Task::batch([
                    refresh_details(state, id),
                    start_default_shell(state, id, visible),
                    automatic_recovery_after_session_sync(state),
                ]);
            }
        }
        Action::SessionDetailsLoaded(epoch, updates) => {
            state.details_refreshing = false;
            if epoch == state.epoch {
                let transcript = apply_projects_updates(state, id, updates, changed);
                if matches!(&state.dialog, Some(Dialog::ReadDraft(key, request)) if draft_text(state, key, request).is_none())
                {
                    state.dialog = None;
                    *changed = true;
                    return Task::batch([transcript, super::terminal::focus(state)]);
                }
                return transcript;
            }
        }
        Action::SelectProject(project) if state.projects.contains_key(&project) => {
            state.agent_menu = None;
            state.default_shell_pending = true;
            state.preferred_directory = None;
            state.require_preferred_project = false;
            if state.error == Some(SWITCHER_PROJECT_MISSING) {
                state.error = None;
            }
            if state.selected.as_ref() != Some(&project) {
                state.selected = Some(project);
                state.dialog = None;
                let sessions = if state.legacy_projects {
                    refresh_sessions(state, id, false)
                } else {
                    Task::none()
                };
                return Task::batch([
                    load_agents(state, id),
                    sessions,
                    start_default_shell(state, id, visible),
                ]);
            }
            return start_default_shell(state, id, visible);
        }
        Action::SelectSession(key) => {
            state.agent_menu = None;
            let changed = state.selected.as_ref() != Some(&key.project);
            if state.locate(&key) {
                if state.require_preferred_project {
                    state.require_preferred_project = false;
                    state.preferred_directory = None;
                    if state.error == Some(SWITCHER_PROJECT_MISSING) {
                        state.error = None;
                    }
                }
                if state.surface == Surface::Terminal {
                    let project = state.projects.get_mut(&key.project).expect("located project");
                    project.selected_gateway_layouts.insert(project.active_layout);
                    state.checkpoint_layout();
                }
                state.default_shell_pending = false;
                let layout = state.projects[&key.project].active_layout;
                let transcript = conversation::refresh_visible(state, id, &[layout]);
                if changed {
                    state.dialog = None;
                    return Task::batch([
                        transcript,
                        load_agents(state, id),
                        super::terminal::focus(state),
                    ]);
                }
                return Task::batch([transcript, super::terminal::focus(state)]);
            }
        }
        Action::OpenAgentMenu(key, point)
            if state.surface == Surface::Workbench
                && state.dialog.is_none()
                && state.visible_agent(&key).is_some() =>
        {
            if let Some(project) = state.selected.as_ref().and_then(|id| state.projects.get_mut(id))
            {
                project.layout_menu = None;
                project.tab_menu = None;
                project.content_menu = None;
                project.content_menu_link = None;
                project.panes.split_menu = None;
            }
            state.agent_menu = Some((key, point));
        }
        Action::CloseAgentMenu => state.agent_menu = None,
        Action::RenameAgent(key)
            if state.agent_menu.take().is_some_and(|(target, _)| target == key)
                && state.visible_agent(&key).is_some() =>
        {
            return update_window(state, id, Action::Rename(key), visible);
        }
        Action::ClearAgentName(key)
            if state.agent_menu.take().is_some_and(|(target, _)| target == key)
                && state.visible_agent(&key).is_some() =>
        {
            if let Some(tab) =
                state.tab_mut(&key).filter(|tab| !employee_target(&tab.session.target))
            {
                tab.name = None;
                state.checkpoint_layout();
            }
        }
        Action::DuplicateAgent(key)
            if state.agent_menu.take().is_some_and(|(target, _)| target == key)
                && state.visible_agent(&key).is_some() =>
        {
            return duplicate_agent_session(state, id, key);
        }
        Action::CopyAgentPath(key)
            if state.agent_menu.take().is_some_and(|(target, _)| target == key)
                && state.visible_agent(&key).is_some() =>
        {
            if let Some(path) = state
                .visible_agent(&key)
                .map(|tab| tab.session.directory.clone())
                .filter(|path| !path.is_empty())
            {
                return iced::clipboard::write(path);
            }
        }
        Action::StopAgent(key)
            if state.agent_menu.take().is_some_and(|(target, _)| target == key)
                && state.visible_agent(&key).is_some() =>
        {
            return stop(state, id, key);
        }
        Action::CloseAgent(key)
            if state.agent_menu.take().is_some_and(|(target, _)| target == key)
                && state.visible_agent(&key).is_some() =>
        {
            return close_tabs(
                state,
                id,
                &key.project,
                std::slice::from_ref(&key.session),
                visible,
            );
        }
        Action::ClearDisconnectedAgents
            if state.surface == Surface::Workbench && state.dialog.is_none() =>
        {
            let keys: Vec<_> = state.disconnected_agents().collect();
            return delete_disconnected_agents(state, id, keys, visible);
        }
        Action::ClearProjectDisconnectedAgents(project)
            if state.surface == Surface::Workbench && state.dialog.is_none() =>
        {
            let keys: Vec<_> =
                state.disconnected_agents().filter(|key| key.project == project).collect();
            return delete_disconnected_agents(state, id, keys, visible);
        }
        Action::ShowLocalTerminal if state.surface == Surface::Terminal => {
            if let Some(project) = state.selected.as_ref().and_then(|id| state.projects.get_mut(id))
            {
                project.selected_gateway_layouts.remove(&project.active_layout);
                project.panes.split_menu = None;
                project.tab_menu = None;
                project.content_menu = None;
                project.content_menu_link = None;
            }
            state.checkpoint_layout();
        }
        Action::AgentsLoaded(epoch, result) if epoch == state.agents_epoch => {
            state.agents_loading = false;
            match result {
                Ok(agents) => {
                    state.agents = agents;
                    reconcile_agent_launch(state);
                    return super::native::prepare(state, id);
                }
                Err(()) => state.error = Some("无法读取可用的 ACP 智能体"),
            }
        }
        Action::Start(project, layout, target, pane)
            if state.selected.as_ref() == Some(&project)
                && state
                    .projects
                    .get(&project)
                    .is_some_and(|project| project.active_layout == layout) =>
        {
            if !launch_target_available(state, &target) {
                return Task::none();
            }
            if shiju_cli_target(&target) {
                return start(state, id, target, pane, None, None, false);
            }
            if matches!(
                &target,
                CliWorkbenchTarget::Acp { .. } | CliWorkbenchTarget::NativeCli { .. }
            ) {
                let open = open_agent_launch(state, id, project, layout, pane, None, target);
                return Task::batch([open, super::native::prepare(state, id)]);
            }
            return start(state, id, target, pane, None, None, false);
        }
        Action::LaunchAgentQuery(query) => {
            if let Some(Dialog::LaunchAgent(dialog)) = state.dialog.as_mut()
                && (dialog.model_picker.open || dialog.native_picker.open)
            {
                dialog.agent_query = query;
                return iced::widget::operation::snap_to(
                    launch_models::control_id(AgentLaunch::MODEL_PICKER_ID, "agents"),
                    iced::widget::operation::RelativeOffset::START,
                );
            }
        }
        Action::LaunchAgentSelected(agent) => {
            let Some(Dialog::LaunchAgent(dialog)) = state.dialog.as_ref() else {
                return Task::none();
            };
            let target = CliWorkbenchTarget::Acp { agent };
            if !dialog.is_current(state)
                || dialog.replace_session.is_some()
                || dialog.is_employee()
                || employee_target(&target)
                || dialog.target == target
                || !(dialog.model_picker.open || dialog.native_picker.open)
            {
                return Task::none();
            }
            let modes = agent_launch_modes(state, &target, false)
                .into_iter()
                .filter(|mode| mode.model_source().is_some())
                .collect::<Vec<_>>();
            let Some(mode) = state
                .preferred_launch_mode(&target, &modes)
                .or_else(|| modes.contains(&dialog.mode).then_some(dialog.mode))
                .or_else(|| modes.first().copied())
            else {
                return Task::none();
            };
            let picker = state
                .preferred_client_model(&target)
                .map_or_else(Default::default, ClientModelPreference::into_picker);
            let Some(Dialog::LaunchAgent(dialog)) = state.dialog.as_mut() else {
                return Task::none();
            };
            dialog.target = target;
            dialog.agent_query.clear();
            dialog.model_picker = picker;
            dialog.model_edited = false;
            dialog.native_key = None;
            dialog.native_picker = super::native::picker(None);
            dialog.mode = mode;
            dialog.mode_edited = true;
            reconcile_agent_launch(state);
            return open_launch_picker(state, id);
        }
        Action::LaunchMode(mode) => {
            if matches!(&state.dialog, Some(Dialog::LaunchAgent(dialog)) if
                agent_launch_modes(state, &dialog.target, dialog.replace_session.is_some()).contains(&mode))
                && let Some(Dialog::LaunchAgent(dialog)) = state.dialog.as_mut()
            {
                let open = dialog.model_picker.open || dialog.native_picker.open;
                dialog.model_picker.dismiss();
                dialog.native_picker.dismiss();
                if dialog.mode != mode {
                    dialog.native_picker = super::native::picker(None);
                    dialog.native_key = None;
                }
                dialog.mode = mode;
                dialog.mode_edited = true;
                if open && mode.model_source().is_some() {
                    return open_launch_picker(state, id);
                }
                return super::native::prepare(state, id);
            }
        }
        Action::LaunchAutoResume(enabled) => {
            if let Some(Dialog::LaunchAgent(dialog)) = &mut state.dialog
                && dialog.recovery_targets.is_some()
            {
                dialog.auto_resume = enabled;
            }
        }
        Action::LaunchRecoveryTargets(epoch, targets) => {
            if let Some(Dialog::LaunchAgent(dialog)) = &mut state.dialog
                && dialog.epoch == epoch
            {
                dialog.recovery_targets = Some(targets);
            }
        }
        Action::ChangeRecovery(key, retry) => {
            let Some(project) = state.projects.get(&key.project) else { return Task::none() };
            let Some(tab) = project.tabs.get(&key.session) else { return Task::none() };
            if !can_change_recovery(project, tab, retry) {
                return Task::none();
            }
            let action = if retry {
                CliWorkbenchRecoveryAction::Retry { session_id: key.session }
            } else {
                CliWorkbenchRecoveryAction::DisableAutomatic { session_id: key.session }
            };
            return Task::done(Message::CliWorkbench(Box::new(Event::Recovery(
                super::recovery::Event::Command(
                    state.surface,
                    state.scope_generation,
                    key.project,
                    action,
                ),
            ))));
        }
        Action::LaunchNativeLoaded(reply) => super::native::loaded(state, id, reply),
        Action::SessionNative(key, action) => return super::native::session(state, id, key, action),
        Action::SessionNativeLoaded(key, generation, write, result) => {
            super::native::session_loaded(state, key, generation, write, result);
        }
        Action::LaunchModel(action) => {
            if action == launch_models::Action::Open
                && let Some(Dialog::LaunchAgent(dialog)) = state.dialog.as_mut()
            {
                dialog.agent_query.clear();
            }
            if matches!(&state.dialog, Some(Dialog::LaunchAgent(dialog)) if dialog.mode == WorkbenchTaskMode::NATIVE_ACP)
            {
                return super::native::launch(state, id, action);
            }
            if let Some(Dialog::LaunchAgent(dialog)) = state.dialog.as_mut()
                && dialog.mode == WorkbenchTaskMode::CLIENT_ACP
                && !matches!(action, launch_models::Action::Native(_))
                && (dialog.model_picker.open || action == launch_models::Action::Open)
            {
                if let launch_models::Action::Settings(settings) = action {
                    // The terminal overlay would otherwise cover the model settings page.
                    state.dialog = None;
                    return Task::done(Message::View(Box::new(
                        crate::app::components::input_panel::model_settings_action(settings),
                    )));
                }
                if matches!(
                    &action,
                    launch_models::Action::Model { .. }
                        | launch_models::Action::Reasoning(_)
                        | launch_models::Action::DefaultModel
                        | launch_models::Action::Source(_),
                ) {
                    dialog.model_edited = true;
                }
                let backend = launch_profile(&state.agents, &dialog.target)
                    .and_then(|agent| agent.matching_backend(None))
                    .unwrap_or_default();
                let mut context = AgentLaunch::model_context(&[], backend);
                context.catalog = AgentLaunch::catalog(&dialog.models);
                return dialog.model_picker.update(context, AgentLaunch::MODEL_PICKER_ID, action);
            }
        }
        Action::LaunchModelsLoaded(epoch, result) => {
            if let Some(Dialog::LaunchAgent(dialog)) = state.dialog.as_mut()
                && dialog.epoch == epoch
            {
                dialog.models = Some(result);
                reconcile_agent_launch(state);
                return super::native::prepare(state, id);
            }
        }
        Action::TerminalEvent(key, event) => return super::terminal::event(state, id, key, event),
        Action::TerminalOutput(key, widget, cursor, result) => {
            *changed |= state
                .tab_mut(&key)
                .is_some_and(|tab| tab.terminal.output_changes_view(&widget, cursor, &result));
            return super::terminal::output(state, id, key, widget, cursor, result, visible);
        }
        Action::TerminalWritten(key, widget, result) => {
            return super::terminal::written(state, id, key, widget, result, visible);
        }
        Action::Started(project_id, layout, target, pane, direction, auto_resume, result) => {
            state.starting = false;
            let employee = state.starting_employee.take();
            if employee_target(&target) && employee.is_none() {
                return Task::none();
            }
            state.epoch += 1;
            let mut tick = Task::none();
            let mut track = Task::none();
            match result {
                Ok(session)
                    if session.project_id == project_id
                        && session.target == target
                        && state.surface.includes_session(&session) =>
                {
                    if !state.workspace.is_dismissed(&project_id, &session.id)
                        && let Some(project) = state.projects.get_mut(&project_id)
                    {
                        let session_id = session.id.clone();
                        let terminal = project.place_started(session, layout, pane, direction);
                        if state.surface == Surface::Workbench && project.tabs[&session_id].hidden {
                            let stop_task = close_dismissed_sessions(state, &project_id);
                            return Task::batch([
                                stop_task,
                                start_default_shell(state, id, visible),
                            ]);
                        }
                        if employee_target(&target)
                            && let Some((name, emp_target)) = employee
                            && let Some(tab) = project.tabs.get_mut(&session_id)
                        {
                            tab.name = Some(name);
                            tab.employee_target = Some(emp_target);
                        }
                        if auto_resume {
                            track = Task::done(Message::CliWorkbench(Box::new(Event::Recovery(
                                super::recovery::Event::Track(
                                    state.surface,
                                    state.scope_generation,
                                    project_id.clone(),
                                ),
                            ))));
                        }
                        if state.surface == Surface::Terminal
                            && project.layout_with_tab(project.tabs[&session_id].view_id)
                                == Some(layout)
                        {
                            project.selected_gateway_layouts.insert(layout);
                        }
                        if terminal && state.selected.as_ref() == Some(&project_id) {
                            tick = Task::done(Message::CliWorkbench(Box::new(Event::TerminalTick)));
                        }
                    }
                }
                Ok(_) => state.error = Some("网关返回无效的工作台会话"),
                Err(error) => state.error = Some(session_error_label(&target, error.code)),
            }
            if state.surface == Surface::Terminal {
                state.checkpoint_layout();
            }
            return Task::batch([tick, track, start_default_shell(state, id, visible)]);
        }
        Action::TabDuplicated(
            project_id,
            layout,
            target,
            pane,
            after_view_id,
            custom_name,
            auto_resume,
            result,
        ) => {
            state.starting = false;
            let employee = state.starting_employee.take();
            if employee_target(&target)
                && (employee.is_none() || state.employee_credential.is_none())
            {
                return Task::none();
            }
            state.epoch += 1;
            let mut tick = Task::none();
            let mut track = Task::none();
            match result {
                Ok(session)
                    if session.project_id == project_id
                        && session.target == target
                        && state.surface.includes_session(&session) =>
                {
                    if !state.workspace.is_dismissed(&project_id, &session.id)
                        && let Some(project) = state.projects.get_mut(&project_id)
                    {
                        let session_id = session.id.clone();
                        let terminal =
                            project.place_duplicated_tab(session, layout, pane, after_view_id);
                        if state.surface == Surface::Workbench && project.tabs[&session_id].hidden {
                            let stop_task = close_dismissed_sessions(state, &project_id);
                            return Task::batch([
                                stop_task,
                                start_default_shell(state, id, visible),
                            ]);
                        }
                        if let Some(tab) = project.tabs.get_mut(&session_id) {
                            if let Some((name, emp_target)) = employee {
                                tab.name = Some(name);
                                tab.employee_target = Some(emp_target);
                            } else if let Some(name) = custom_name {
                                tab.name = Some(name);
                            }
                        }
                        if auto_resume {
                            track = Task::done(Message::CliWorkbench(Box::new(Event::Recovery(
                                super::recovery::Event::Track(
                                    state.surface,
                                    state.scope_generation,
                                    project_id.clone(),
                                ),
                            ))));
                        }
                        if state.surface == Surface::Terminal
                            && project.layout_with_tab(project.tabs[&session_id].view_id)
                                == Some(layout)
                        {
                            project.selected_gateway_layouts.insert(layout);
                        }
                        if terminal && state.selected.as_ref() == Some(&project_id) {
                            tick = Task::done(Message::CliWorkbench(Box::new(Event::TerminalTick)));
                        }
                    }
                }
                Ok(_) => state.error = Some("网关返回无效的工作台会话"),
                Err(error) => state.error = Some(session_error_label(&target, error.code)),
            }
            state.checkpoint_layout();
            return Task::batch([tick, track, start_default_shell(state, id, visible)]);
        }
        Action::LayoutDuplicated(project_id, layout, select_gateway, template, outcomes) => {
            state.starting = false;
            state.starting_employee = None;
            state.epoch += 1;
            let mut tick = Task::none();
            let mut any_auto_resume = false;
            let mut any_placed = false;
            let mut slot_views = std::collections::HashMap::with_capacity(outcomes.len());
            let mut remaining = std::collections::HashSet::with_capacity(outcomes.len());
            let layout_exists = state.projects.get(&project_id).is_some_and(|project| {
                project.active_layout == layout || project.parked_layouts.contains_key(&layout)
            });
            for (slot, outcome) in outcomes.into_iter().enumerate() {
                if employee_target(&outcome.target) && state.employee_credential.is_none() {
                    continue;
                }
                match outcome.result {
                    Ok(session)
                        if session.project_id == project_id
                            && session.target == outcome.target
                            && state.surface.includes_session(&session) =>
                    {
                        if state.workspace.is_dismissed(&project_id, &session.id) {
                            continue;
                        }
                        let Some(project) = state.projects.get_mut(&project_id) else {
                            continue;
                        };
                        let session_id = session.id.clone();
                        let view_id = project
                            .tabs
                            .entry(session_id.clone())
                            .or_insert_with(|| super::Tab::new(session))
                            .view_id;
                        if !layout_exists {
                            project.hide(&session_id);
                            continue;
                        }
                        if let Some(owner) = project.layout_with_tab(view_id)
                            && let Some(panes) = project.layout_mut(owner)
                        {
                            panes.remove(view_id);
                        }
                        if let Some(tab) = project.tabs.get_mut(&session_id) {
                            if tab.session.capabilities.terminal && tab.terminal.view.is_none() {
                                tab.terminal.fresh = true;
                                tab.terminal.suppress_initial_focus = false;
                            }
                            tab.hidden = false;
                            if let Some((name, emp_target)) = outcome.employee {
                                tab.name = Some(name);
                                tab.employee_target = Some(emp_target);
                            } else if let Some(name) = outcome.custom_name {
                                tab.name = Some(name);
                            }
                            if tab.session.capabilities.terminal
                                && project.active_layout == layout
                                && state.selected.as_ref() == Some(&project_id)
                            {
                                tick = Task::done(Message::CliWorkbench(Box::new(Event::TerminalTick)));
                            }
                        }
                        if outcome.auto_resume {
                            any_auto_resume = true;
                        }
                        slot_views.insert(slot, view_id);
                        remaining.insert(view_id);
                        any_placed = true;
                    }
                    Ok(_) => state.error = Some("网关返回无效的工作台会话"),
                    Err(error) => {
                        state.error = Some(session_error_label(&outcome.target, error.code));
                    }
                }
            }
            if !layout_exists {
                let stop_task = close_dismissed_sessions(state, &project_id);
                return Task::batch([stop_task, start_default_shell(state, id, visible)]);
            }
            if any_placed && let Some(project) = state.projects.get_mut(&project_id) {
                let restored = template.restore(
                    |slot| slot.and_then(|index| slot_views.get(&index).copied()),
                    &mut remaining,
                );
                if let Some(panes) = project.layout_mut(layout) {
                    *panes = restored;
                }
                if state.surface == Surface::Terminal && select_gateway {
                    project.selected_gateway_layouts.insert(layout);
                }
            }
            state.checkpoint_layout();
            let track = if any_auto_resume {
                Task::done(Message::CliWorkbench(Box::new(Event::Recovery(super::recovery::Event::Track(
                    state.surface,
                    state.scope_generation,
                    project_id.clone(),
                )))))
            } else {
                Task::none()
            };
            let fallback = if !any_placed
                && state.surface == Surface::Workbench
                && state.selected.as_ref() == Some(&project_id)
                && state
                    .projects
                    .get(&project_id)
                    .is_some_and(|p| p.active_layout == layout && p.panes.is_empty())
            {
                fill_empty_layout(state, id, visible)
            } else {
                start_default_shell(state, id, visible)
            };
            return Task::batch([tick, track, fallback]);
        }
        Action::ReconnectTerminal(key) if visible => {
            if state.selected.as_ref() != Some(&key.project) {
                return Task::none();
            }
            let Some(tab) = state.tab_mut(&key) else { return Task::none() };
            if !tab.session.capabilities.terminal || tab.stopping || tab.terminal.finished {
                return Task::none();
            }
            tab.terminal.retry_now();
            let focus =
                tab.terminal.view.as_ref().map_or_else(Task::none, |view| {
                    iced_term::TerminalView::focus(view.widget_id())
                });
            return Task::batch([
                focus,
                refresh_sessions(state, id, false),
                Task::done(Message::CliWorkbench(Box::new(Event::TerminalTick))),
            ]);
        }
        Action::Reopen(key) => return reopen(state, id, key, false),
        Action::ResumeConversation(key) => return reopen(state, id, key, true),
        Action::Reopened(key, target, auto_resume, result) => {
            state.starting = false;
            let employee = state.starting_employee.take();
            if employee_target(&target) && employee.is_none() {
                return Task::none();
            }
            state.epoch += 1;
            let mut tick = Task::none();
            let mut track = Task::none();
            match result {
                Ok(session)
                    if session.project_id == key.project
                        && session.target == target
                        && state.surface.includes_session(&session) =>
                {
                    if !state.workspace.is_dismissed(&key.project, &session.id)
                        && let Some(project) = state.projects.get_mut(&key.project)
                    {
                        let is_terminal = session.capabilities.terminal;
                        let session_id = session.id.clone();
                        let listed_exit = project.tabs.get(&key.session).is_some_and(|tab| {
                            !tab.missing && tab.session.state == Process::Exited
                        });
                        if !project.replace_missing_tab(&key.session, session.clone()) {
                            project
                                .tabs
                                .entry(session_id.clone())
                                .or_insert_with(|| super::Tab::new(session));
                            project.hide(&session_id);
                            if state.surface == Surface::Workbench {
                                let stop_task = close_dismissed_sessions(state, &key.project);
                                return Task::batch([
                                    stop_task,
                                    start_default_shell(state, id, visible),
                                ]);
                            }
                        } else {
                            if listed_exit && session_id != key.session {
                                state.workspace.dismiss_session(key.project.clone(), key.session.clone());
                            }
                            if is_terminal && state.selected.as_ref() == Some(&key.project) {
                                tick = Task::done(Message::CliWorkbench(Box::new(Event::TerminalTick)));
                            }
                        }
                        if employee_target(&target)
                            && let Some((name, emp_target)) = employee
                            && let Some(tab) = project.tabs.get_mut(&session_id)
                        {
                            tab.name = Some(name);
                            tab.employee_target = Some(emp_target);
                        }
                        if auto_resume {
                            track = Task::done(Message::CliWorkbench(Box::new(Event::Recovery(
                                super::recovery::Event::Track(
                                    state.surface,
                                    state.scope_generation,
                                    key.project.clone(),
                                ),
                            ))));
                        }
                    }
                }
                Ok(_) => {
                    if let Some(tab) = state.tab_mut(&key) {
                        tab.action_error = Some("网关返回无效的工作台会话");
                    }
                }
                Err(error) => {
                    if let Some(tab) = state.tab_mut(&key) {
                        tab.action_error = Some(session_error_label(&target, error.code));
                    }
                }
            }
            state.checkpoint_layout();
            return Task::batch([tick, track, start_default_shell(state, id, visible)]);
        }
        Action::CloseTab(key) => {
            return close_tabs(
                state,
                id,
                &key.project,
                std::slice::from_ref(&key.session),
                visible,
            );
        }
        Action::Stop(key) => return stop(state, id, key),
        Action::Stopped(key, result) => {
            state.epoch += 1;
            if let Some(tab) = state.tab_mut(&key) {
                tab.finish_stop(result);
                if tab.recovery.is_some() && tab.action_error.is_none() {
                    return Task::done(Message::CliWorkbench(Box::new(Event::Recovery(
                        super::recovery::Event::Track(
                            state.surface,
                            state.scope_generation,
                            key.project,
                        ),
                    ))));
                }
            }
        }
        Action::Rename(key) => {
            if let Some(tab) =
                state.projects.get(&key.project).and_then(|project| project.tabs.get(&key.session))
            {
                let name = super::view::tab_label(state, tab);
                state.dialog = Some(Dialog::Rename(key, name));
                return iced::widget::operation::focus(super::view::DIALOG_INPUT);
            }
        }
        Action::SendReply(key) => return send_reply(state, id, key),
        Action::Conversation(key, action) => {
            return conversation::handle_action(state, id, &key, action, changed);
        }
        Action::Draft(value) => match state.dialog.as_mut() {
            Some(Dialog::Rename(_, draft) | Dialog::RenameLayout(_, _, draft)) => *draft = value,
            _ => {}
        },
        Action::Dismiss => {
            if let Some(Dialog::Collaboration(key, _)) = state.dialog.take() {
                return super::collaboration::restore_focus(state, &key);
            }
            return super::terminal::focus(state);
        }
        Action::ShowDraft(key, request) => {
            let changed = state.selected.as_ref() != Some(&key.project);
            if draft_text(state, &key, &request).is_some() && state.locate(&key) {
                state.dialog = Some(Dialog::ReadDraft(key, request));
                if changed {
                    state.preferred_directory = None;
                    state.require_preferred_project = false;
                    return load_agents(state, id);
                }
            }
        }
        Action::CopyDraft(key, request) => {
            if let Some(text) = draft_text(state, &key, &request) {
                return iced::clipboard::write(text.to_owned());
            }
        }
        Action::PasteDraft(key, request) => {
            if visible && !state.legacy_projects && state.selected.as_ref() == Some(&key.project)
                && state.projects.get(&key.project).and_then(|p| p.tabs.get(&key.session))
                    .is_some_and(|t| super::collaboration::manual(t) && t.resolving_draft.is_none())
                && matches!(&state.dialog, Some(Dialog::ReadDraft(target, current)) if target == &key && current == &request)
                && let Some(text) = draft_text(state, &key, &request).map(str::to_owned)
            {
                return super::terminal::paste_prompt(state, id, key, text);
            }
        }
        Action::ResolveDraft(key, request, action) => {
            return resolve_draft(state, id, key, request, action);
        }
        Action::DraftResolved(key, request, result) => {
            state.epoch += 1;
            if let Some(tab) = state.tab_mut(&key) {
                tab.resolving_draft = None;
                match result {
                    Ok(message)
                        if message.id.request_id == request
                            && message.id.target_session_id == key.session =>
                    {
                        tab.drafts.retain(|draft| draft.id.request_id != request);
                        if matches!(&state.dialog, Some(Dialog::ReadDraft(target, current)) if target == &key && current == &request)
                        {
                            state.dialog = None;
                        }
                        state.apply_turn(&key, &request, Ok(message), false);
                        return Task::batch([
                            super::terminal::focus(state),
                            refresh_sessions(state, id, false),
                        ]);
                    }
                    Ok(_) => state.error = Some("网关返回无效的工作台会话"),
                    Err(error) => state.error = Some(error_label(error.code)),
                }
            }
        }
        Action::Confirm => return confirm(state, id),
        Action::Approve(key, request, reply) => return approve(state, id, key, request, reply),
        Action::Approved(key, request, applied) => {
            state.epoch += 1;
            if let Some(tab) = state.tab_mut(&key)
                && tab.approving.as_deref() == Some(&request)
            {
                tab.approving = None;
                if applied && tab.approval.as_ref().is_some_and(|approval| approval.id == request) {
                    tab.approval = None;
                }
                if !applied {
                    tab.action_error = Some("提交审批失败，请重试");
                }
            }
        }
        Action::Panel(project, layout, message) => {
            return panel(state, id, &project, layout, message);
        }
        Action::GroupAgentsByProject(grouped) => state.group_agents_by_project = grouped,
        Action::ResizeSidebarWidth(event) => {
            state.sidebar_layout.resize_width(event);
        }
        Action::ResizeSidebarSections(event) => {
            state.sidebar_layout.resize_sections(event);
        }
        Action::NewLayout(project) if state.selected.as_ref() == Some(&project) => {
            if state.projects.get_mut(&project).is_some_and(Project::new_layout) {
                return fill_empty_layout(state, id, visible);
            }
        }
        Action::DuplicateLayout(project, source_layout)
            if state.selected.as_ref() == Some(&project)
                && state.dialog.is_none()
                && !state.starting =>
        {
            let new_layout =
                state.projects.get_mut(&project).filter(|p| !p.disconnected).and_then(|p| {
                    p.layout_menu = None;
                    p.duplicate_layout_slot(source_layout)
                });
            if let Some(new_layout) = new_layout {
                return duplicate_existing_layout(
                    state,
                    id,
                    &project,
                    source_layout,
                    new_layout,
                    false,
                    visible,
                );
            }
        }
        Action::SelectLayout(project, layout) if state.selected.as_ref() == Some(&project) => {
            if state.projects.get_mut(&project).is_some_and(|project| project.select_layout(layout))
            {
                return fill_empty_layout(state, id, visible);
            }
        }
        Action::MoveLayout(project, source, target)
            if state.selected.as_ref() == Some(&project) && state.dialog.is_none() =>
        {
            if state.projects.get_mut(&project).is_some_and(|p| p.move_layout(source, target)) {
                state.checkpoint_layout();
            }
        }
        Action::CloseLayout(project, layout) if state.selected.as_ref() == Some(&project) => {
            if state.projects.get_mut(&project).is_some_and(|project| project.close_layout(layout))
            {
                let stop_task = close_dismissed_sessions(state, &project);
                return Task::batch([stop_task, fill_empty_layout(state, id, visible)]);
            }
        }
        Action::CloseLayouts(project, layout, scope)
            if state.selected.as_ref() == Some(&project) =>
        {
            if state
                .projects
                .get_mut(&project)
                .is_some_and(|project| project.close_layouts(layout, scope))
            {
                let stop_task = close_dismissed_sessions(state, &project);
                return Task::batch([stop_task, fill_empty_layout(state, id, visible)]);
            }
        }
        Action::OpenLayoutMenu(project, layout, point)
            if state.selected.as_ref() == Some(&project) && state.dialog.is_none() =>
        {
            state.agent_menu = None;
            if let Some(project) = state.projects.get_mut(&project).filter(|project| {
                project.active_layout == layout || project.parked_layouts.contains_key(&layout)
            }) {
                project.tab_menu = None;
                project.content_menu = None;
                project.content_menu_link = None;
                project.panes.split_menu = None;
                project.layout_menu = Some((layout, point));
            }
        }
        Action::CloseLayoutMenu(project) => {
            if let Some(project) = state.projects.get_mut(&project) {
                project.layout_menu = None;
            }
        }
        Action::RenameLayout(project, layout, title)
            if state.selected.as_ref() == Some(&project) && state.dialog.is_none() =>
        {
            if let Some(current) = state.projects.get_mut(&project).filter(|current| {
                current.active_layout == layout || current.parked_layouts.contains_key(&layout)
            }) {
                current.layout_menu = None;
                state.dialog = Some(Dialog::RenameLayout(project, layout, title));
                return iced::widget::operation::focus(super::view::DIALOG_INPUT);
            }
        }
        Action::TerminalClipboard(key, terminal_id, text) if visible => {
            if let Some(text) = text {
                return super::terminal::event(
                    state,
                    id,
                    key,
                    iced_term::Event::BackendCall(
                        terminal_id,
                        iced_term::BackendCommand::Paste(text),
                    ),
                );
            }
        }
        _ => {}
    }
    Task::none()
}

fn panel(
    state: &mut Workbench,
    id: window::Id,
    project_id: &str,
    layout: u64,
    event: desktop_terminal::message::Message,
) -> Task<Message> {
    use desktop_terminal::message::{ContentAction, Message as Panel, TerminalMessage as Term};

    if state.selected.as_deref() != Some(project_id)
        || state.dialog.is_some()
        || state.projects.get(project_id).is_none_or(|project| project.active_layout != layout)
    {
        return Task::none();
    }
    let event = match event {
        Panel::Terminal(event) => event,
        Panel::Batch(events) => {
            return Task::batch(
                events.into_iter().map(|event| panel(state, id, project_id, layout, event)),
            );
        }
        Panel::Hide => return Task::none(),
    };
    let Some(project) = state.projects.get_mut(project_id) else { return Task::none() };
    let gateway_strip =
        state.surface == Surface::Terminal && !project.selected_gateway_layouts.contains(&layout);
    if gateway_strip
        && !matches!(
            &event,
            Term::Select(_)
                | Term::Close(_)
                | Term::CloseTabs(..)
                | Term::SwapTabs(..)
                | Term::Duplicate(_)
                | Term::RenameStart(_)
                | Term::TabContextOpen(..)
                | Term::TabContextClose
        )
    {
        return Task::none();
    }
    let key = |view_id| {
        project
            .tab_for_view(view_id)
            .map(|tab| SessionKey { project: project_id.into(), session: tab.session.id.clone() })
    };
    match event {
        Term::Select(view_id) => {
            if let Some(key) = key(view_id) {
                return update_window(state, id, Action::SelectSession(key), true);
            }
        }
        Term::Close(view_id) => {
            let key = key(view_id);
            project.tab_menu = None;
            if let Some(key) = key {
                return update_window(state, id, Action::CloseTab(key), true);
            }
        }
        Term::CloseTabs(view_id, scope) => {
            project.tab_menu = None;
            let strip_ids;
            let tabs: &[u64] = if gateway_strip {
                strip_ids = project.layout_tabs().map(|tab| tab.view_id).collect::<Vec<_>>();
                &strip_ids
            } else {
                project.panes.tabs_containing(view_id)
            };
            let sessions: Vec<_> = scope
                .targets(tabs, view_id)
                .iter()
                .filter_map(|&id| project.tab_for_view(id).map(|tab| tab.session.id.clone()))
                .collect();
            if !sessions.is_empty() {
                return close_tabs(state, id, project_id, &sessions, true);
            }
        }
        Term::RenameStart(view_id) => {
            if let Some(key) = key(view_id) {
                project.tab_menu = None;
                return update_window(state, id, Action::Rename(key), true);
            }
        }
        Term::Duplicate(view_id) => {
            project.tab_menu = None;
            project.content_menu = None;
            project.content_menu_link = None;
            project.panes.split_menu = None;
            return start_duplicated_tab(state, id, project_id, layout, view_id);
        }
        Term::TabContextOpen(view_id, x, y) => {
            state.agent_menu = None;
            project.layout_menu = None;
            project.content_menu = None;
            project.content_menu_link = None;
            project.panes.split_menu = None;
            project.tab_menu = Some((view_id, x, y));
        }
        Term::TabContextClose => project.tab_menu = None,
        Term::PasteDroppedPaths(view_id, paths) => {
            let Some(key) = key(view_id).filter(|_| project.panes.is_visible_tab(view_id)) else {
                return Task::none();
            };
            let text = desktop_terminal::Shell::Sh.format_paste_paths(&paths);
            if text.is_empty() {
                return Task::none();
            }
            project.panes.select(view_id);
            return Task::batch([
                super::terminal::backend_action(
                    state,
                    id,
                    key,
                    iced_term::BackendCommand::Paste(text),
                ),
                super::terminal::focus(state),
            ]);
        }
        Term::ContentMenuOpen(view_id, position) => {
            state.agent_menu = None;
            project.panes.select(view_id);
            project.content_menu = Some((view_id, position));
            project.content_menu_link = project.tab_for_view(view_id).and_then(|tab| {
                let link = desktop_terminal::terminal_panel::terminal_link_at(
                    tab.terminal.view.as_ref()?.terminal(),
                    view_id,
                    position,
                )?;
                if matches!(link, iced_term::ResolvedLink::Path(_))
                    && (matches!(tab.session.target, CliWorkbenchTarget::Ssh { .. })
                        || !crate::app::config::gateway_client_endpoint().is_loopback())
                {
                    return None;
                }
                Some(link)
            });
            return super::terminal::focus(state);
        }
        Term::ContentMenuClose => {
            project.content_menu = None;
            project.content_menu_link = None;
        }
        Term::ClipboardShortcut(widget_id, action) => {
            let Some(tab) =
                project.active_tab().filter(|tab| project.panes.is_visible_tab(tab.view_id))
            else {
                return Task::none();
            };
            let Some(view) =
                tab.terminal.view.as_ref().filter(|view| view.widget_id() == widget_id)
            else {
                return Task::none();
            };
            let key = SessionKey { project: project_id.into(), session: tab.session.id.clone() };
            return terminal_clipboard(id, state.scope_generation, key, view, action);
        }
        Term::ToggleSplitMenu(pane) => {
            project.panes.split_menu = (project.panes.split_menu != Some(pane)).then_some(pane);
        }
        Term::CloseSplitMenu => project.panes.split_menu = None,
        Term::ResizePane(instance, event) if instance == project.panes.instance => {
            project.panes.resize(event);
        }
        Term::DockTab(instance, pane, tab, target) if instance == project.panes.instance => {
            if project.panes.dock_tab(pane, tab, target) {
                project.tab_menu = None;
                project.content_menu = None;
                project.content_menu_link = None;
                state.checkpoint_layout();
                return super::terminal::focus(state);
            }
        }
        Term::SwapTabs(instance, tab, other) if instance == project.panes.instance => {
            project.tab_menu = None;
            if project.panes.swap_tabs(tab, other) {
                project.content_menu = None;
                project.content_menu_link = None;
                state.checkpoint_layout();
                if !gateway_strip {
                    return super::terminal::focus(state);
                }
            }
        }
        Term::TogglePaneMaximized(instance, pane) if instance == project.panes.instance => {
            if project.panes.grid.get(pane).is_some() {
                if project.panes.grid.maximized() == Some(pane) {
                    project.panes.grid.restore();
                } else {
                    project.panes.grid.maximize(pane);
                }
                project.panes.focused = pane;
                return super::terminal::focus(state);
            }
        }
        Term::Split(instance, pane, direction) if instance == project.panes.instance => {
            project.panes.split_menu = None;
            let project = &state.projects[project_id];
            let current = project
                .panes
                .grid
                .get(pane)
                .and_then(|pane| pane.active_id)
                .and_then(|id| project.tab_for_view(id));
            if let Some(target) = split_target(state, current) {
                if matches!(&target, CliWorkbenchTarget::Acp { .. }) {
                    let split_native = current.is_some_and(|tab| {
                        tab.session.acp_model_source == Some(AcpModelSource::CliLocal)
                    });
                    let open = open_agent_launch(
                        state,
                        id,
                        project_id.into(),
                        layout,
                        pane,
                        Some(direction),
                        target,
                    );
                    if split_native
                        && let Some(Dialog::LaunchAgent(dialog)) = &mut state.dialog
                    {
                        dialog.mode = WorkbenchTaskMode::NATIVE_ACP;
                        dialog.mode_edited = true;
                    }
                    return Task::batch([open, super::native::prepare(state, id)]);
                }
                return start(state, id, target, pane, Some(direction), None, false);
            }
        }
        Term::ContentMenuAction(view_id, action) => {
            let Some(key) = key(view_id) else { return Task::none() };
            project.content_menu = None;
            let link = project.content_menu_link.take();
            let pane = project.panes.focused;
            match action {
                ContentAction::OpenLink
                | ContentAction::RevealInFinder
                | ContentAction::OpenWithDefaultApp
                | ContentAction::CopyLink => {
                    let Some(link) = link else { return Task::none() };
                    let directory = project.tab_for_view(view_id).and_then(|tab| {
                        tab.terminal
                            .view
                            .as_ref()
                            .and_then(|view| view.terminal().working_directory())
                            .filter(|dir| !dir.as_os_str().is_empty())
                            .or_else(|| {
                                (!tab.session.directory.is_empty())
                                    .then(|| std::path::PathBuf::from(&tab.session.directory))
                            })
                            .or_else(|| {
                                (!project.directory.is_empty())
                                    .then(|| std::path::PathBuf::from(&project.directory))
                            })
                    });
                    return match (action, link) {
                        (ContentAction::OpenLink, iced_term::ResolvedLink::Path(path)) => {
                            crate::app::message::terminal::open_path_with_goto(
                                Some(&mut state.pending_preview_goto),
                                &path,
                                directory.as_deref(),
                            )
                        }
                        (ContentAction::OpenLink, iced_term::ResolvedLink::Url(url)) => {
                            crate::app::message::terminal::open_terminal_url(url)
                        }
                        (ContentAction::RevealInFinder, iced_term::ResolvedLink::Path(path)) => {
                            crate::app::message::terminal::reveal_path_in_finder(
                                &path,
                                directory.as_deref(),
                            )
                        }
                        (
                            ContentAction::OpenWithDefaultApp,
                            iced_term::ResolvedLink::Path(path),
                        ) => crate::app::message::terminal::open_path_with_default_app(
                            &path,
                            directory.as_deref(),
                        ),
                        (ContentAction::CopyLink, iced_term::ResolvedLink::Path(path)) => {
                            crate::app::message::terminal::copy_terminal_path(
                                &path,
                                directory.as_deref(),
                            )
                        }
                        (ContentAction::CopyLink, iced_term::ResolvedLink::Url(url)) => {
                            iced::clipboard::write(url)
                        }
                        _ => Task::none(),
                    };
                }
                ContentAction::NewTerminal | ContentAction::Split(_) => {
                    let direction = match action {
                        ContentAction::Split(direction) => Some(direction),
                        _ => None,
                    };
                    let target = project
                        .tab_for_view(view_id)
                        .map(|tab| &tab.session.target)
                        .filter(|target| matches!(target, CliWorkbenchTarget::Ssh { .. }))
                        .cloned()
                        .unwrap_or(CliWorkbenchTarget::Shell);
                    return start(state, id, target, pane, direction, None, false);
                }
                ContentAction::CloseTab => {
                    return update_window(state, id, Action::CloseTab(key), true);
                }
                ContentAction::AddNote(target) => {
                    if let Some(view) = project.tab_for_view(view_id).and_then(|tab| tab.terminal.view.as_ref()) {
                        target.submit(view.terminal().selected_text());
                    }
                }
                ContentAction::Copy | ContentAction::Paste | ContentAction::PasteText => {
                    if let Some(view) = project
                        .active_tab()
                        .filter(|tab| tab.view_id == view_id)
                        .and_then(|tab| tab.terminal.view.as_ref())
                    {
                        return terminal_clipboard(id, state.scope_generation, key, view, action);
                    }
                }
                ContentAction::SelectAll | ContentAction::Clear => {
                    let command = if matches!(action, ContentAction::SelectAll) {
                        iced_term::BackendCommand::SelectAll
                    } else {
                        iced_term::BackendCommand::Clear
                    };
                    return super::terminal::backend_action(state, id, key, command);
                }
                ContentAction::AskInChat | ContentAction::InsertInChat => {}
            }
        }
        _ => {}
    }
    Task::none()
}

fn terminal_clipboard(
    id: window::Id,
    generation: u64,
    key: SessionKey,
    view: &desktop_terminal::attached::AttachedTerminal,
    action: desktop_terminal::message::ContentAction,
) -> Task<Message> {
    use desktop_terminal::message::ContentAction;

    match action {
        ContentAction::Copy => {
            let text = view.terminal().selected_text();
            if text.is_empty() { Task::none() } else { iced::clipboard::write(text) }
        }
        ContentAction::Paste | ContentAction::PasteText => {
            let terminal_id = view.terminal().id;
            iced::clipboard::read().map(move |text| {
                response(id, generation, Action::TerminalClipboard(key.clone(), terminal_id, text))
            })
        }
        _ => Task::none(),
    }
}

pub(super) fn split_target(state: &Workbench, current: Option<&Tab>) -> Option<CliWorkbenchTarget> {
    let current = current?;
    let target = if matches!(current.session.target, CliWorkbenchTarget::Ssh { .. }) {
        current.session.target.clone()
    } else if state.terminal_available {
        CliWorkbenchTarget::Shell
    } else {
        current.session.target.clone()
    };
    launch_target_available(state, &target).then_some(target)
}

pub(super) fn launch_target_available(state: &Workbench, target: &CliWorkbenchTarget) -> bool {
    match target {
        CliWorkbenchTarget::Shell => state.surface != Surface::Terminal && state.terminal_available,
        CliWorkbenchTarget::Ssh { connection_id } => state.ssh.connection(connection_id).is_some(),
        CliWorkbenchTarget::NativeCli { app_id } => {
            let legacy_codex = state.legacy_native_catalog && app_id == super::CODEX_APP_ID;
            state.terminal_available
                && (legacy_codex || state.native_apps.iter().any(|app| &app.id == app_id))
        }
        CliWorkbenchTarget::Acp { agent } => {
            state.agents.iter().any(|profile| &profile.key == agent)
        }
        CliWorkbenchTarget::ManagedCodex { .. } => managed_codex_available(state),
    }
}

pub(super) fn managed_codex_available(state: &Workbench) -> bool {
    cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && state.surface == Surface::Workbench
        && state.terminal_available
        && agent_launch_profile(state, &native_codex_target())
            .is_some_and(|agent| agent.supports(AcpModelSource::SessionModel))
}

fn close_dismissed_sessions(state: &mut Workbench, project_id: &str) -> Task<Message> {
    let stop_targets = state.finish_tab_close(project_id);
    let Some(base_client) = client(state) else {
        return Task::none();
    };
    let tasks: Vec<_> = stop_targets
        .into_iter()
        .filter(|(_, target)| !target_uses_pty(target) || state.pty_available(target))
        .map(|(session_id, target)| {
            let client = for_target(base_client.clone(), state, &target);
            let project = project_id.to_owned();
            Task::future(async move {
                let _ = client.cli_workbench_stop(&project, &session_id).await;
            })
            .discard()
        })
        .collect();
    if tasks.is_empty() { Task::none() } else { Task::batch(tasks) }
}

fn target_uses_pty(target: &CliWorkbenchTarget) -> bool {
    !matches!(target, CliWorkbenchTarget::Acp { .. })
}

fn close_tabs(
    state: &mut Workbench,
    id: window::Id,
    project_id: &str,
    sessions: &[String],
    visible: bool,
) -> Task<Message> {
    let mut emptied_layout = false;
    let mut affected_selected_active = false;
    let is_selected = state.selected.as_deref() == Some(project_id);
    if let Some(project) = state.projects.get_mut(project_id) {
        let was_empty = project.panes.is_empty();
        for session in sessions {
            if is_selected
                && let Some(view_id) = project.tabs.get(session).map(|tab| tab.view_id)
                && project.layout_with_tab(view_id) == Some(project.active_layout)
            {
                affected_selected_active = true;
            }
            project.hide(session);
        }
        if project.panes.is_empty() {
            project.selected_gateway_layouts.remove(&project.active_layout);
            emptied_layout = !was_empty && is_selected;
        }
    }
    let stop_task = close_dismissed_sessions(state, project_id);
    let next_task = if emptied_layout {
        fill_empty_layout(state, id, visible)
    } else if is_selected && affected_selected_active {
        super::terminal::focus(state)
    } else {
        Task::none()
    };
    Task::batch([stop_task, next_task])
}

fn delete_disconnected_agents(
    state: &mut Workbench,
    id: window::Id,
    keys: impl IntoIterator<Item = SessionKey>,
    visible: bool,
) -> Task<Message> {
    let mut removed = false;
    let mut affected_active_layout = false;
    for key in keys {
        let Some(view_id) = state.disconnected_agent(&key).map(|tab| tab.view_id) else { continue };
        let project = state.projects.get_mut(&key.project).expect("agent project exists");
        affected_active_layout |= state.selected.as_ref() == Some(&key.project)
            && project.layout_with_tab(view_id) == Some(project.active_layout);
        project.hide(&key.session);
        project.tabs.remove(&key.session);
        state.workspace.dismiss_session(key.project, key.session);
        removed = true;
    }
    if !removed {
        return Task::none();
    }
    state.checkpoint_layout();
    if affected_active_layout {
        if state.selected_project().is_some_and(|(_, project)| project.panes.is_empty()) {
            return fill_empty_layout(state, id, visible);
        }
        return super::terminal::focus(state);
    }
    Task::none()
}

fn fill_empty_layout(state: &mut Workbench, id: window::Id, visible: bool) -> Task<Message> {
    state.default_shell_pending = state.surface != Surface::Terminal;
    Task::batch([super::terminal::focus(state), start_default_shell(state, id, visible)])
}

pub(super) fn start_default_shell(
    state: &mut Workbench,
    id: window::Id,
    visible: bool,
) -> Task<Message> {
    if !visible || !state.default_shell_pending || state.discovering || state.recovery_discovering {
        return Task::none();
    }
    let Some(project) = state.selected.as_ref().and_then(|id| state.projects.get(id)) else {
        return Task::none();
    };
    if !project.layout_loaded || project.disconnected || project.recovery_pending {
        return Task::none();
    }

    if state.dialog.is_some() || !project.panes.is_empty() {
        state.default_shell_pending = false;
        return Task::none();
    }
    if state.starting {
        return Task::none();
    }
    let pane = project.panes.focused;
    state.default_shell_pending = false;
    start(state, id, CliWorkbenchTarget::Shell, pane, None, None, false)
}

pub(in crate::app) fn native_codex_target() -> CliWorkbenchTarget {
    CliWorkbenchTarget::NativeCli { app_id: super::CODEX_APP_ID.into() }
}

fn native_launch_target(
    state: &Workbench,
    target: &CliWorkbenchTarget,
) -> Option<CliWorkbenchTarget> {
    if shiju_cli_target(target) {
        return None;
    }
    let target = match target {
        CliWorkbenchTarget::NativeCli { .. } => target.clone(),
        CliWorkbenchTarget::Acp { .. } => CliWorkbenchTarget::NativeCli {
            app_id: agent_native_app_id(agent_launch_profile(state, target)?)?.into(),
        },
        _ => return None,
    };
    launch_target_available(state, &target).then_some(target)
}

pub(super) fn agent_launch_modes(
    state: &Workbench,
    target: &CliWorkbenchTarget,
    fixed_target: bool,
) -> Vec<WorkbenchTaskMode> {
    WorkbenchTaskMode::ALL
        .into_iter()
        .filter(|mode| match mode.model_source() {
            Some(source) => {
                (!fixed_target || matches!(target, CliWorkbenchTarget::Acp { .. }))
                    && agent_launch_profile(state, target)
                        .is_some_and(|agent| agent.supports_workbench(source))
            }
            None => {
                (!fixed_target || matches!(target, CliWorkbenchTarget::NativeCli { .. }))
                    && native_launch_target(state, target).is_some()
            }
        })
        .collect()
}

fn open_launch_picker(state: &mut Workbench, id: window::Id) -> Task<Message> {
    let Some(Dialog::LaunchAgent(dialog)) = state.dialog.as_mut() else { return Task::none() };
    if dialog.mode == WorkbenchTaskMode::NATIVE_ACP {
        let prepare = super::native::prepare(state, id);
        let open = super::native::launch(state, id, launch_models::Action::Open);
        Task::batch([prepare, open])
    } else {
        dialog.model_picker.open = true;
        iced::widget::operation::focus(launch_models::control_id(
            AgentLaunch::MODEL_PICKER_ID,
            "search",
        ))
    }
}

fn open_agent_launch(
    state: &mut Workbench,
    id: window::Id,
    project: String,
    layout: u64,
    pane: pane_grid::Pane,
    direction: Option<pane_grid::Direction>,
    target: CliWorkbenchTarget,
) -> Task<Message> {
    let (Some(client), Some(project_state)) = (client(state), state.projects.get(&project)) else {
        return Task::none();
    };
    let Some(pane_state) = project_state.panes.grid.get(pane) else { return Task::none() };
    if state.starting || state.dialog.is_some() || project_state.disconnected {
        return Task::none();
    }
    let directory = if direction.is_some() {
        let Some(tab) = pane_state.active_id.and_then(|id| project_state.tab_for_view(id)) else {
            return Task::none();
        };
        tab.session.directory.clone()
    } else {
        project_state.directory.clone()
    };
    let generation = state.scope_generation;
    state.agent_launch_epoch += 1;
    let epoch = state.agent_launch_epoch;
    if employee_target(&target) {
        state.dialog = Some(Dialog::LaunchAgent(AgentLaunch {
            agent_query: String::new(),
            target,
            project,
            layout,
            pane,
            direction,
            replace_session: None,
            epoch,
            mode: WorkbenchTaskMode::NATIVE_ACP,
            mode_edited: false,
            recovery_targets: Some(Vec::new()),
            auto_resume: false,
            employee: None,
            models: None,
            native_picker: super::native::picker(None),
            native_key: None,
            model_picker: Default::default(),
            model_edited: false,
        }));
        return Task::none();
    }
    let modes = agent_launch_modes(state, &target, false);
    let mode = default_agent_launch_mode(state, &target, &modes);
    let model_picker = state
        .preferred_client_model(&target)
        .map_or_else(Default::default, ClientModelPreference::into_picker);
    // The project catalog is shared by all agents selectable in this dialog.
    let load_models = state.agents_loading
        || modes.contains(&WorkbenchTaskMode::CLIENT_ACP)
        || (modes.contains(&WorkbenchTaskMode::NATIVE_ACP)
            && state.agents.iter().any(|agent| agent.supports_workbench(AcpModelSource::SessionModel)));
    let recovery = {
        let client = client.clone();
        let project = project.clone();
        Task::perform(
            async move { super::recovery::supported_targets(&client, &project).await },
            move |targets| response(id, generation, Action::LaunchRecoveryTargets(epoch, targets)),
        )
    };
    state.dialog = Some(Dialog::LaunchAgent(AgentLaunch {
        agent_query: String::new(),
        target,
        project,
        layout,
        pane,
        direction,
        replace_session: None,
        epoch,
        mode,
        mode_edited: false,
        recovery_targets: None,
        auto_resume: true,
        employee: None,
        models: None,
        native_picker: super::native::picker(None),
        native_key: None,
        model_picker,
        model_edited: false,
    }));
    if !load_models {
        return recovery;
    }
    let models = Task::perform(
        async move {
            let catalog = client.provider_list(Some(&directory)).await.map_err(|_| ())?;
            let connected = catalog.connected;
            let providers = catalog
                .all
                .into_iter()
                .filter(|provider| provider.id != "acp" && connected.contains(&provider.id))
                .map(|mut provider| {
                    provider.models.retain(|_, model| {
                        model.status == "active"
                            && model.capabilities.toolcall
                            && model.capabilities.input.text
                    });
                    (provider.id.clone(), provider)
                })
                .filter(|(_, provider)| !provider.models.is_empty())
                .collect();
            let models = desktop_settings_providers::models::summarize_models(providers);
            Ok(models)
        },
        move |result| response(id, generation, Action::LaunchModelsLoaded(epoch, result)),
    );
    Task::batch([recovery, models])
}

pub(super) fn agent_launch_options(
    state: &Workbench,
    dialog: &AgentLaunch,
) -> Option<(CliWorkbenchTarget, Option<CliWorkbenchAcpOptions>)> {
    if dialog.recovery_targets.is_none() || !dialog.is_current(state) {
        return None;
    }
    if !agent_launch_modes(state, &dialog.target, dialog.replace_session.is_some())
        .contains(&dialog.mode)
    {
        return None;
    }
    let Some(source) = dialog.mode.model_source() else {
        return native_launch_target(state, &dialog.target).map(|target| (target, None));
    };
    let agent = agent_launch_profile(state, &dialog.target)?;
    let employee_target = if dialog.is_employee() {
        if source != AcpModelSource::CliLocal || state.employee_credential.is_none() {
            return None;
        }
        Some(dialog.employee.as_ref()?.target.clone())
    } else {
        None
    };
    let (model, reasoning_effort) = match source {
        AcpModelSource::CliLocal => (None, None),
        AcpModelSource::SessionModel => {
            let models = dialog.models.as_ref()?.as_ref().ok()?;
            let context = AgentLaunch::model_context(models, agent.matching_backend(None)?);
            if !dialog.model_picker.can_submit(context) {
                return None;
            }
            (
                dialog.model_picker.model.as_ref()?.model.clone(),
                dialog.model_picker.reasoning_effort,
            )
        }
    };
    Some((
        CliWorkbenchTarget::Acp { agent: agent.key.clone() },
        Some(CliWorkbenchAcpOptions {
            acp_native_selection: if source == AcpModelSource::CliLocal && employee_target.is_none() {
                if !dialog.native_picker.can_submit(super::native::context(agent.matching_backend(None)?))
                    || dialog.native_key.is_some() && dialog.native_key != super::native::preference_key(state, dialog)
                {
                    return None;
                }
                dialog.native_picker.acp_native_selection().cloned()
            } else {
                None
            },
            model_source: source,
            model,
            reasoning_effort,
            employee_target,
        }),
    ))
}

pub(super) fn start(
    state: &mut Workbench,
    id: window::Id,
    target: CliWorkbenchTarget,
    pane: pane_grid::Pane,
    direction: Option<pane_grid::Direction>,
    acp: Option<CliWorkbenchAcpOptions>,
    auto_resume: bool,
) -> Task<Message> {
    let (Some(project), Some(client)) = (state.selected.clone(), client(state)) else {
        return Task::none();
    };
    let Some(project_state) = state.projects.get(&project) else { return Task::none() };
    let Some(pane_state) = project_state.panes.grid.get(pane) else { return Task::none() };
    if state.starting || project_state.disconnected || !launch_target_available(state, &target) {
        return Task::none();
    }
    let directory = if direction.is_some() {
        let Some(tab) = pane_state.active_id.and_then(|id| project_state.tab_for_view(id)) else {
            return Task::none();
        };
        Some(tab.session.directory.clone())
    } else {
        None
    };
    let acp = match (&target, acp) {
        (CliWorkbenchTarget::Acp { agent }, Some(options)) => {
            if !state.agents.iter().any(|profile| {
                &profile.key == agent && profile.supports_workbench(options.model_source)
            }) {
                return Task::none();
            }
            Some(options)
        }
        (CliWorkbenchTarget::Acp { .. }, None) => return Task::none(),
        (_, _) => None,
    };
    let layout = project_state.active_layout;
    state.starting = true;
    let generation = state.scope_generation;
    state.error = None;
    let ssh_surface =
        matches!(&target, CliWorkbenchTarget::Ssh { .. }).then(|| state.surface.ssh_surface());
    let client = for_target(client, state, &target);
    let request = StartCliWorkbenchSession {
        target,
        directory,
        ssh_surface,
        acp,
        auto_resume,
        continue_latest: false,
        initial_prompt: None,
    };
    Task::perform(
        async move {
            let result = client.cli_workbench_start(&project, &request).await;
            (project, request.target, result)
        },
        move |(project, target, result)| {
            response(
                id,
                generation,
                Action::Started(project, layout, target, pane, direction, auto_resume, result),
            )
        },
    )
}

#[derive(Clone)]
struct DuplicateTabSpec {
    request: StartCliWorkbenchSession,
    check_recovery: bool,
    custom_name: Option<String>,
    employee: Option<(String, desktop_session::session::agent::EmployeeTarget)>,
}

pub(super) fn can_duplicate_agent(
    state: &Workbench,
    project_id: &str,
    project: &Project,
    tab: &super::Tab,
) -> bool {
    (state.selected.as_deref() == Some(project_id)
        || !matches!(
            tab.session.target,
            CliWorkbenchTarget::Acp { .. } | CliWorkbenchTarget::ManagedCodex { .. }
        ))
        && can_duplicate_tab(state, project, tab)
}

pub(super) fn can_duplicate_tab(state: &Workbench, project: &Project, tab: &super::Tab) -> bool {
    !state.starting
        && state.dialog.is_none()
        && !project.disconnected
        && client(state).is_some()
        && duplicate_tab_spec(state, tab).is_some()
}

fn duplicate_tab_spec(state: &Workbench, tab: &super::Tab) -> Option<DuplicateTabSpec> {
    if tab.native_picker.native_pending() {
        return None;
    }
    let target = tab.session.target.clone();
    if !launch_target_available(state, &target) {
        return None;
    }
    let (acp, employee) =
        match &target {
            CliWorkbenchTarget::Acp { agent } if employee_target(&target) => {
                state.employee_credential.as_ref()?;
                let emp_target = tab.employee_target.clone()?;
                let emp_name = tab.name.clone()?;
                if !state.agents.iter().any(|profile| {
                    &profile.key == agent && profile.supports_workbench(AcpModelSource::CliLocal)
                }) {
                    return None;
                }
                (
                    Some(CliWorkbenchAcpOptions {
                        acp_native_selection: None,
                        model_source: AcpModelSource::CliLocal,
                        model: None,
                        reasoning_effort: None,
                        employee_target: Some(emp_target.clone()),
                    }),
                    Some((emp_name, emp_target)),
                )
            }
            CliWorkbenchTarget::Acp { agent } => {
                let model_source = tab.session.acp_model_source.unwrap_or(AcpModelSource::CliLocal);
                if !state.agents.iter().any(|profile| {
                    &profile.key == agent && profile.supports_workbench(model_source)
                }) {
                    return None;
                }
                let (model, reasoning_effort) = match model_source {
                    AcpModelSource::CliLocal => (None, None),
                    AcpModelSource::SessionModel => {
                        (Some(tab.session.acp_model.clone()?), tab.session.reasoning_effort)
                    }
                };
                (
                    Some(CliWorkbenchAcpOptions {
                        acp_native_selection: tab.session.acp_native_selection.clone()
                            .filter(|_| model_source == AcpModelSource::CliLocal),
                        model_source,
                        model,
                        reasoning_effort,
                        employee_target: None,
                    }),
                    None,
                )
            }
            _ => (None, None),
        };
    let (auto_resume, check_recovery) = if employee.is_some()
        || matches!(&target, CliWorkbenchTarget::Shell | CliWorkbenchTarget::Ssh { .. })
        || shiju_cli_target(&target)
    {
        (false, false)
    } else if let Some(record) = &tab.recovery {
        (record.auto_resume, false)
    } else {
        (false, true)
    };
    let directory =
        (!tab.session.directory.trim().is_empty()).then(|| tab.session.directory.clone());
    let ssh_surface =
        matches!(&target, CliWorkbenchTarget::Ssh { .. }).then(|| state.surface.ssh_surface());
    let custom_name = if employee.is_some() { None } else { tab.name.clone() };
    Some(DuplicateTabSpec {
        request: StartCliWorkbenchSession {
            target,
            directory,
            ssh_surface,
            acp,
            auto_resume,
            continue_latest: false,
            initial_prompt: None,
        },
        check_recovery,
        custom_name,
        employee,
    })
}

fn duplicate_agent_session(
    state: &mut Workbench,
    id: window::Id,
    key: SessionKey,
) -> Task<Message> {
    let can_duplicate = state
        .projects
        .get(&key.project)
        .and_then(|project| {
            project
                .tabs
                .get(&key.session)
                .map(|tab| can_duplicate_agent(state, &key.project, project, tab))
        })
        .unwrap_or(false);
    if !can_duplicate {
        return Task::none();
    }
    let changed = state.selected.as_ref() != Some(&key.project);
    if !state.locate(&key) {
        return Task::none();
    }
    if state.require_preferred_project {
        state.require_preferred_project = false;
        state.preferred_directory = None;
        if state.error == Some(SWITCHER_PROJECT_MISSING) {
            state.error = None;
        }
    }
    state.default_shell_pending = false;
    let project = &state.projects[&key.project];
    let layout = project.active_layout;
    let view_id = project.tabs[&key.session].view_id;
    let dup = start_duplicated_tab(state, id, &key.project, layout, view_id);
    if changed {
        return Task::batch([dup, load_agents(state, id)]);
    }
    dup
}

fn start_duplicated_tab(
    state: &mut Workbench,
    id: window::Id,
    project_id: &str,
    layout: u64,
    view_id: u64,
) -> Task<Message> {
    let Some(base_client) = client(state) else {
        return Task::none();
    };
    let Some(project_state) = state.projects.get(project_id) else {
        return Task::none();
    };
    if project_state.active_layout != layout {
        return Task::none();
    }
    let Some(pane) = project_state
        .panes
        .grid
        .iter()
        .find_map(|(&pane, item)| item.tabs.contains(&view_id).then_some(pane))
    else {
        return Task::none();
    };
    let Some(tab) = project_state.tab_for_view(view_id) else {
        return Task::none();
    };
    if !can_duplicate_tab(state, project_state, tab) {
        return Task::none();
    }
    let Some(mut spec) = duplicate_tab_spec(state, tab) else {
        return Task::none();
    };
    let project = project_id.to_owned();
    let generation = state.scope_generation;
    let target_client = for_target(base_client.clone(), state, &spec.request.target);
    state.starting = true;
    state.starting_employee = spec.employee.clone();
    state.error = None;
    Task::perform(
        async move {
            if spec.check_recovery {
                spec.request.auto_resume =
                    super::recovery::supported_targets(&base_client, &project)
                        .await
                        .contains(&spec.request.target);
            }
            let result = target_client.cli_workbench_start(&project, &spec.request).await;
            (project, spec.request.target, spec.custom_name, spec.request.auto_resume, result)
        },
        move |(project, target, custom_name, auto_resume, result)| {
            response(
                id,
                generation,
                Action::TabDuplicated(
                    project,
                    layout,
                    target,
                    pane,
                    view_id,
                    custom_name,
                    auto_resume,
                    result,
                ),
            )
        },
    )
}

pub(super) fn duplicate_existing_layout(
    state: &mut Workbench,
    id: window::Id,
    project_id: &str,
    source_layout: u64,
    new_layout: u64,
    select_gateway: bool,
    visible: bool,
) -> Task<Message> {
    let (template, specs) = {
        let Some(project_state) = state.projects.get(project_id) else {
            return Task::none();
        };
        if project_state.disconnected || state.starting || state.dialog.is_some() {
            return Task::none();
        }
        let Some(source_panes) = project_state.layout_panes(source_layout) else {
            return Task::none();
        };
        let mut specs = Vec::new();
        let mut slot_by_view = std::collections::HashMap::new();
        for view_id in source_panes.grid.iter().flat_map(|(_, pane)| pane.tabs.iter().copied()) {
            if slot_by_view.contains_key(&view_id) {
                continue;
            }
            if let Some(spec) =
                project_state.tab_for_view(view_id).and_then(|tab| duplicate_tab_spec(state, tab))
            {
                let slot = specs.len();
                specs.push(spec);
                slot_by_view.insert(view_id, slot);
            }
        }
        let template = desktop_terminal::workspace::SavedLayout::capture(source_panes, |view_id| {
            slot_by_view.get(&view_id).copied()
        });
        (template, specs)
    };
    if specs.is_empty() {
        if state.surface == Surface::Terminal {
            return Task::none();
        }
        state.checkpoint_layout();
        return fill_empty_layout(state, id, visible);
    }
    let Some(base_client) = client(state) else {
        if state.surface == Surface::Workbench {
            state.checkpoint_layout();
            return fill_empty_layout(state, id, visible);
        }
        return Task::none();
    };
    let tasks: Vec<_> = specs
        .into_iter()
        .map(|spec| {
            let client = for_target(base_client.clone(), state, &spec.request.target);
            (client, spec)
        })
        .collect();
    let project = project_id.to_owned();
    let generation = state.scope_generation;
    state.starting = true;
    state.error = None;
    Task::perform(
        async move {
            let supported = if tasks.iter().any(|(_, spec)| spec.check_recovery) {
                super::recovery::supported_targets(&base_client, &project).await
            } else {
                Vec::new()
            };
            let mut outcomes = Vec::with_capacity(tasks.len());
            for (client, mut spec) in tasks {
                if spec.check_recovery {
                    spec.request.auto_resume = supported.contains(&spec.request.target);
                }
                let result = client.cli_workbench_start(&project, &spec.request).await;
                outcomes.push(DuplicateOutcome {
                    target: spec.request.target,
                    custom_name: spec.custom_name,
                    employee: spec.employee,
                    auto_resume: spec.request.auto_resume,
                    result,
                });
            }
            (project, outcomes)
        },
        move |(project, outcomes)| {
            response(
                id,
                generation,
                Action::LayoutDuplicated(project, new_layout, select_gateway, template, outcomes),
            )
        },
    )
}

fn stop(state: &mut Workbench, id: window::Id, key: SessionKey) -> Task<Message> {
    let Some(client) = session_client(state, &key) else { return Task::none() };
    let generation = state.scope_generation;
    if state.projects.get(&key.project).is_none_or(|project| project.disconnected) {
        return Task::none();
    }
    let allowed = state
        .projects
        .get(&key.project)
        .and_then(|project| project.tabs.get(&key.session))
        .is_some_and(|tab| {
            !tab.session.capabilities.terminal || state.pty_available(&tab.session.target)
        });
    let Some(tab) = state.tab_mut(&key).filter(|_| allowed) else {
        return Task::none();
    };
    if !tab.begin_stop() {
        return Task::none();
    }
    state.error = None;
    Task::perform(
        async move {
            let result = client.cli_workbench_stop(&key.project, &key.session).await;
            (key, result)
        },
        move |(key, result)| response(id, generation, Action::Stopped(key, result)),
    )
}

pub(super) fn can_reopen(state: &Workbench, project: &Project, tab: &super::Tab) -> bool {
    tab.reopenable_session()
        && !tab.stopping
        && !tab.native_picker.native_pending()
        && tab.recovery.is_none()
        && !project.recovery_pending
        && !tab.hidden
        && !project.disconnected
        && !state.discovering
        && !state.starting
        && launch_target_available(state, &tab.session.target)
}

pub(super) fn can_continue_conversation(
    state: &Workbench,
    project: &Project,
    tab: &super::Tab,
) -> bool {
    can_reopen(state, project, tab)
        && matches!(
            &tab.session.target,
            CliWorkbenchTarget::NativeCli { app_id }
                if state.native_apps.iter().any(|app| &app.id == app_id && app.supports_continue)
        )
}

pub(super) fn can_change_recovery(project: &Project, tab: &super::Tab, retry: bool) -> bool {
    !project.recovery_pending && has_recovery_action(project, tab, retry)
}

pub(super) fn has_recovery_action(project: &Project, tab: &super::Tab, retry: bool) -> bool {
    if project.disconnected || tab.stopping {
        return false;
    }
    tab.recovery.as_ref().is_some_and(|record| {
        if retry {
            matches!(
                record.status,
                CliWorkbenchRecoveryStatus::Ready
                    | CliWorkbenchRecoveryStatus::WaitingForProcess
                    | CliWorkbenchRecoveryStatus::Unavailable
            ) && !matches!(
                record.reason,
                Some(
                    CliWorkbenchRecoveryReason::DifferentHost
                        | CliWorkbenchRecoveryReason::MissingReference
                )
            )
        } else {
            record.auto_resume
                && !record.automatic_attempts_exhausted
                && tab.session.state != Process::Ready
                && !matches!(
                    record.status,
                    CliWorkbenchRecoveryStatus::Attached
                        | CliWorkbenchRecoveryStatus::Reopened
                        | CliWorkbenchRecoveryStatus::Stopped
                )
        }
    })
}

fn reopen(
    state: &mut Workbench,
    id: window::Id,
    key: SessionKey,
    continue_latest: bool,
) -> Task<Message> {
    if state.dialog.is_some() || state.selected.as_deref() != Some(key.project.as_str()) {
        return Task::none();
    }
    let Some(project) = state.projects.get(&key.project) else {
        return Task::none();
    };
    let Some(tab) = project.tabs.get(&key.session).filter(|tab| {
        if continue_latest {
            can_continue_conversation(state, project, tab)
        } else {
            can_reopen(state, project, tab)
        }
    }) else {
        return Task::none();
    };
    let Some(pane) = project
        .panes
        .grid
        .iter()
        .find_map(|(pane, item)| (item.active_id == Some(tab.view_id)).then_some(*pane))
    else {
        return Task::none();
    };
    let target = tab.session.target.clone();
    if matches!(&target, CliWorkbenchTarget::Acp { .. }) {
        if continue_latest {
            return Task::none();
        }
        let modes = agent_launch_modes(state, &target, true);
        let saved_mode = tab.session.acp_model_source.and_then(|source| {
            modes.iter().copied().find(|mode| mode.model_source() == Some(source))
        });
        let saved_model = tab.session.acp_model.clone().map(|model| ClientModelPreference {
            model,
            reasoning_effort: tab.session.reasoning_effort,
        });
        let task = open_agent_launch(
            state,
            id,
            key.project.clone(),
            project.active_layout,
            pane,
            None,
            target,
        );
        if let Some(Dialog::LaunchAgent(dialog)) = &mut state.dialog {
            dialog.replace_session = Some(key);
            if let Some(mode) = saved_mode {
                dialog.mode = mode;
                dialog.mode_edited = true;
            } else if !modes.contains(&dialog.mode) {
                dialog.mode = *modes.first().unwrap_or(&WorkbenchTaskMode::NATIVE_ACP);
            }
            if let Some(client_model) = saved_model {
                dialog.model_picker = client_model.into_picker();
                dialog.model_edited = true;
            }
        }
        return Task::batch([task, super::native::prepare(state, id)]);
    }
    reopen_saved_session(state, id, key, target, None, None, continue_latest)
}

fn reopen_saved_session(
    state: &mut Workbench,
    id: window::Id,
    key: SessionKey,
    target: CliWorkbenchTarget,
    acp: Option<CliWorkbenchAcpOptions>,
    auto_resume: Option<bool>,
    continue_latest: bool,
) -> Task<Message> {
    let Some(client) = client(state) else { return Task::none() };
    if state.selected.as_deref() != Some(key.project.as_str()) {
        return Task::none();
    }
    let Some(project) = state.projects.get(&key.project) else {
        return Task::none();
    };
    let Some(tab) = project.tabs.get(&key.session).filter(|tab| {
        tab.session.target == target
            && if continue_latest {
                can_continue_conversation(state, project, tab)
            } else {
                can_reopen(state, project, tab)
            }
    }) else {
        return Task::none();
    };
    let client = for_target(client, state, &target);
    let mut request = StartCliWorkbenchSession {
        directory: Some(tab.session.directory.clone()),
        ssh_surface: matches!(&target, CliWorkbenchTarget::Ssh { .. })
            .then(|| state.surface.ssh_surface()),
        target,
        acp,
        auto_resume: false,
        continue_latest,
        initial_prompt: None,
    };
    state.starting = true;
    let generation = state.scope_generation;
    if let Some(tab) = state.tab_mut(&key) {
        tab.action_error = None;
    }
    Task::perform(
        async move {
            request.auto_resume = match auto_resume {
                Some(enabled) => enabled,
                None if !employee_target(&request.target)
                    && !matches!(
                        &request.target,
                        CliWorkbenchTarget::Shell | CliWorkbenchTarget::Ssh { .. }
                    )
                    && !matches!(
                        &request.target,
                        CliWorkbenchTarget::NativeCli { app_id }
                            if app_id == vw_api_types::cli_workbench::SHIJU_CLI_APP_ID
                    ) =>
                {
                    super::recovery::supported_targets(&client, &key.project)
                        .await
                        .contains(&request.target)
                }
                None => false,
            };
            let result = client.cli_workbench_start(&key.project, &request).await;
            (key, request.target, request.auto_resume, result)
        },
        move |(key, target, auto_resume, result)| {
            response(id, generation, Action::Reopened(key, target, auto_resume, result))
        },
    )
}

fn default_agent_launch_mode(
    state: &Workbench,
    target: &CliWorkbenchTarget,
    modes: &[WorkbenchTaskMode],
) -> WorkbenchTaskMode {
    let fallback = match target {
        CliWorkbenchTarget::NativeCli { .. } if modes.contains(&WorkbenchTaskMode::Tui) => {
            WorkbenchTaskMode::Tui
        }
        _ => *modes.first().unwrap_or(&WorkbenchTaskMode::NATIVE_ACP),
    };
    state.preferred_launch_mode(target, modes).unwrap_or(fallback)
}

fn reconcile_agent_launch(state: &mut Workbench) {
    let Some((target, replace_session, is_employee, mode_edited, model_edited, has_model)) =
        state.dialog.as_ref().and_then(|dialog| match dialog {
            Dialog::LaunchAgent(dialog) => Some((
                dialog.target.clone(),
                dialog.replace_session.is_some(),
                dialog.is_employee(),
                dialog.mode_edited,
                dialog.model_edited,
                dialog.model_picker.model.is_some(),
            )),
            _ => None,
        })
    else {
        return;
    };
    if is_employee {
        return;
    }
    let modes = agent_launch_modes(state, &target, replace_session);
    let next_mode = (!mode_edited).then(|| default_agent_launch_mode(state, &target, &modes));
    let next_picker = (!replace_session && !model_edited && !has_model)
        .then(|| state.preferred_client_model(&target).map(ClientModelPreference::into_picker))
        .flatten();
    let backend = launch_profile(&state.agents, &target)
        .and_then(|agent| agent.matching_backend(None))
        .map(str::to_owned);
    let Some(Dialog::LaunchAgent(dialog)) = state.dialog.as_mut() else { return };
    if let Some(mode) = next_mode {
        dialog.mode = mode;
    }
    if let Some(mut picker) = next_picker {
        picker.open = dialog.model_picker.open;
        dialog.model_picker = picker;
    }
    if let (Some(Ok(models)), Some(backend)) = (&dialog.models, backend.as_deref()) {
        dialog.model_picker.reconcile(AgentLaunch::model_context(models, backend));
    }
}

fn confirm(state: &mut Workbench, id: window::Id) -> Task<Message> {
    match state.dialog.as_ref() {
        Some(Dialog::LaunchAgent(dialog)) => {
            let Some((target, acp)) = agent_launch_options(state, dialog) else {
                return Task::none();
            };
            let pane = dialog.pane;
            let direction = dialog.direction;
            let replace = dialog.replace_session.clone();
            let auto_resume = dialog.auto_resume && dialog.supports_auto_resume(&target);
            let dialog_target = dialog.target.clone();
            let mode = dialog.mode;
            let native = if mode == WorkbenchTaskMode::NATIVE_ACP && replace.is_none() {
                super::native::preference_key(state, dialog)
                    .map(|key| (key, dialog.native_picker.acp_native_selection().cloned()))
            } else {
                None
            };
            let edited_client_model = dialog
                .model_edited
                .then(|| {
                    let models = dialog.models.as_ref()?.as_ref().ok()?;
                    let agent = agent_launch_profile(state, &dialog.target)?;
                    let context = AgentLaunch::model_context(models, agent.matching_backend(None)?);
                    if !dialog.model_picker.can_submit(context) {
                        return None;
                    }
                    Some(ClientModelPreference {
                        model: dialog.model_picker.model.as_ref()?.model.clone()?,
                        reasoning_effort: dialog.model_picker.reasoning_effort,
                    })
                })
                .flatten();
            state.starting_employee = dialog
                .employee
                .as_ref()
                .map(|employee| (employee.name.clone(), employee.target.clone()));
            state.dialog = None;
            if !employee_target(&dialog_target) {
                let update_mode = replace.is_none().then_some(mode);
                let client_model = acp
                    .as_ref()
                    .and_then(|options| {
                        (options.model_source == AcpModelSource::SessionModel)
                            .then(|| {
                                options.model.as_ref().map(|model| ClientModelPreference {
                                    model: model.clone(),
                                    reasoning_effort: options.reasoning_effort,
                                })
                            })
                            .flatten()
                    })
                    .or(edited_client_model);
                state.record_launch_preference(&dialog_target, update_mode, client_model, native);
            }
            if let Some(key) = replace {
                return reopen_saved_session(state, id, key, target, acp, Some(auto_resume), false);
            }
            return start(state, id, target, pane, direction, acp, auto_resume);
        }
        Some(Dialog::Rename(_, draft)) if !draft.trim().is_empty() => {
            if let Some(Dialog::Rename(key, draft)) = state.dialog.take()
                && let Some(tab) = state.tab_mut(&key)
            {
                tab.name = Some(draft.trim().chars().take(80).collect());
                state.checkpoint_layout();
            }
            return super::terminal::focus(state);
        }
        Some(Dialog::RenameLayout(_, _, draft)) if !draft.trim().is_empty() => {
            if let Some(Dialog::RenameLayout(project, layout, draft)) = state.dialog.take()
                && let Some(project) = state.projects.get_mut(&project)
                && (project.active_layout == layout || project.parked_layouts.contains_key(&layout))
            {
                project.layout_names.insert(layout, draft.trim().chars().take(80).collect());
            }
            return super::terminal::focus(state);
        }
        _ => {}
    }
    Task::none()
}

fn active_conversation<'a>(state: &'a mut Workbench, key: &SessionKey) -> Option<&'a mut Tab> {
    if state.dialog.is_some() || state.selected.as_ref() != Some(&key.project) {
        return None;
    }
    let project = state.projects.get_mut(&key.project)?;
    let tab = project.tabs.get_mut(&key.session)?;
    (matches!(&tab.session.target, CliWorkbenchTarget::Acp { .. })
        && !project.disconnected
        && project.panes.is_visible_tab(tab.view_id))
    .then_some(tab)
}

fn send_reply(state: &mut Workbench, id: window::Id, key: SessionKey) -> Task<Message> {
    let Some(client) = session_client(state, &key) else { return Task::none() };
    let generation = state.scope_generation;
    let Some(tab) =
        active_conversation(state, &key).filter(|tab| tab.can_send() && tab.can_edit_reply())
    else {
        return Task::none();
    };
    let Some(prompt) = tab.reply_text() else { return Task::none() };
    let Ok(request) = ordered_id::ascending(ordered_id::Prefix::Message, None) else {
        tab.action_error = Some("无法生成工作台请求编号");
        return Task::none();
    };
    tab.action_error = None;
    tab.turns.push(Turn {
        request: request.clone(),
        prompt: Some(prompt.clone()),
        snapshot: None,
        error: None,
        recover: true,
        submitting: Some(id),
        subscribing: false,
    });
    state.epoch += 1;
    let transcript = conversation::sync(state, &key);
    let submit = Task::perform(
        async move {
            let payload = SendCliWorkbenchMessage { request_id: request.clone(), text: prompt };
            let result = client.cli_workbench_send(&key.project, &key.session, &payload).await;
            (key, request, result)
        },
        move |(key, request, result)| response(id, generation, Action::Sent(key, request, result)),
    );
    Task::batch([transcript, submit])
}

fn update_turn(
    state: &mut Workbench,
    id: window::Id,
    key: SessionKey,
    request: String,
    result: Result<CliWorkbenchMessage, CliWorkbenchError>,
    submitted: bool,
) -> Task<Message> {
    let received = result.is_ok();
    let refresh_status = state.apply_turn(&key, &request, result, submitted);
    let transcript = conversation::sync(state, &key);
    let subscription =
        if received { subscribe_turn(state, id, key, request) } else { Task::none() };
    let sessions = if refresh_status { refresh_sessions(state, id, false) } else { Task::none() };
    Task::batch([transcript, subscription, sessions])
}

fn subscribe_turn(
    state: &mut Workbench,
    id: window::Id,
    key: SessionKey,
    request: String,
) -> Task<Message> {
    let Some(client) = session_client(state, &key) else { return Task::none() };
    let generation = state.scope_generation;
    let Some(tab) = state.tab_mut(&key) else { return Task::none() };
    if !matches!(tab.session.target, CliWorkbenchTarget::Acp { .. }) {
        return Task::none();
    }
    let Some(turn) = tab.turns.iter_mut().find(|turn| turn.request == request && !turn.subscribing)
    else {
        return Task::none();
    };
    let Some(snapshot) = turn.snapshot.as_ref().filter(|snapshot| !snapshot.is_settled()) else {
        return Task::none();
    };
    let revision = snapshot.revision;
    turn.subscribing = true;
    Task::perform(
        async move {
            let snapshot = client
                .cli_workbench_subscribe(&key.project, &key.session, &request, revision)
                .await
                .ok()
                .filter(|snapshot| {
                    snapshot.id.target_session_id == key.session
                        && snapshot.id.request_id == request
                        && snapshot.revision >= revision
                });
            (key, request, snapshot)
        },
        move |(key, request, snapshot)| {
            response(id, generation, Action::TurnUpdated(key, request, snapshot))
        },
    )
}

pub(super) fn draft_text<'a>(
    state: &'a Workbench,
    key: &SessionKey,
    request: &str,
) -> Option<&'a str> {
    state
        .projects
        .get(&key.project)?
        .tabs
        .get(&key.session)?
        .drafts
        .iter()
        .find(|draft| draft.id.request_id == request)
        .map(|draft| draft.text.as_str())
}

fn resolve_draft(
    state: &mut Workbench,
    id: window::Id,
    key: SessionKey,
    request: String,
    action: CliWorkbenchDraftAction,
) -> Task<Message> {
    if !state.terminal_available
        || state.projects.get(&key.project).is_none_or(|project| project.disconnected)
        || !matches!(&state.dialog, Some(Dialog::ReadDraft(target, current)) if target == &key && current == &request)
        || draft_text(state, &key, &request).is_none()
    {
        return Task::none();
    }
    let Some(client) = client(state) else { return Task::none() };
    let Some(tab) = state.tab_mut(&key) else { return Task::none() };
    if tab.resolving_draft.is_some() {
        return Task::none();
    }
    tab.resolving_draft = Some(request.clone());
    state.error = None;
    let generation = state.scope_generation;
    Task::perform(
        async move {
            let result = client
                .cli_workbench_resolve_draft(&key.project, &key.session, &request, action)
                .await;
            (key, request, result)
        },
        move |(key, request, result)| {
            response(id, generation, Action::DraftResolved(key, request, result))
        },
    )
}

fn approve(
    state: &mut Workbench,
    id: window::Id,
    key: SessionKey,
    request: String,
    reply: PendingPermissionReplyDto,
) -> Task<Message> {
    let Some(client) = client(state) else { return Task::none() };
    let generation = state.scope_generation;
    if state.projects.get(&key.project).is_none_or(|project| project.disconnected)
        || matches!(reply, PendingPermissionReplyDto::Always)
    {
        return Task::none();
    }
    let Some(tab) = state.tab_mut(&key) else { return Task::none() };
    if tab.approving.is_some()
        || tab.approval.as_ref().is_none_or(|approval| approval.id != request)
    {
        return Task::none();
    }
    tab.approving = Some(request.clone());
    tab.action_error = None;
    let directory = tab.session.directory.clone();
    Task::perform(
        async move {
            let interaction = GatewayInteractionClient::new(client.transport().clone());
            let applied = interaction
                .permission_reply(&request, reply, Some(&directory), None)
                .await
                .unwrap_or(false);
            (key, request, applied)
        },
        move |(key, request, applied)| {
            response(id, generation, Action::Approved(key, request, applied))
        },
    )
}

pub(super) fn session_error_label(target: &CliWorkbenchTarget, code: Code) -> &'static str {
    if code == Code::Unauthorized && employee_target(target) {
        "无法验证识矩账号，请重新登录后重试"
    } else {
        error_label(code)
    }
}

pub(in crate::app) fn error_label(code: Code) -> &'static str {
    match code {
        Code::InvalidRequest => "工作台请求无效",
        Code::NotFound | Code::Closed => "工作台会话或请求已结束",
        Code::RequestConflict => "工作台请求编号冲突",
        Code::AwaitingApproval => "目标会话正在等待审批",
        Code::Busy => "目标会话忙，请稍后重试",
        Code::Unavailable => "目标暂不可用",
        Code::Disconnected => "工作台与网关断开连接",
        Code::Cancelled => "工作台请求已取消",
        Code::TimedOut => "工作台请求超时",
        Code::TurnFailed => "ACP 请求失败",
        Code::Unauthorized => "网关拒绝了工作台请求",
        Code::GatewayFailure => "工作台网关请求失败",
    }
}

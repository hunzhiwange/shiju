use std::collections::HashSet;

use iced::{
    Task,
    futures::{StreamExt, stream},
    task,
};
use vw_api_types::cli_workbench::{
    CliWorkbenchErrorCode as Code, CliWorkbenchProcessState as Process, CliWorkbenchProject,
    CliWorkbenchRecovery, CliWorkbenchRecoveryAction as Action,
    CliWorkbenchRecoveryReason as Reason, CliWorkbenchRecoveryStatus as Status,
    CliWorkbenchSession, CliWorkbenchTarget,
};
use vw_gateway_client::GatewayClient;

use super::{App, Message, Project, Surface, Workbench, update::Scope};

#[derive(Default)]
pub(super) struct State {
    pub(super) account_ready: bool,
    pub(super) generation: u64,
    scope: Option<Scope>,
    catalog_requested: bool,
    // Dropping the scope cancels automatic requests that have not reached the gateway.
    _automatic_task: Option<task::Handle>,
    pending: HashSet<String>,
    tracked: HashSet<String>,
    retry_discovery: HashSet<String>,
    refresh_after_pending: HashSet<String>,
    poll_scheduled: bool,
}

#[derive(Clone)]
pub(crate) enum Event {
    Catalog(u64, Result<Vec<CliWorkbenchProject>, String>),
    Snapshot(u64, String, Snapshot),
    Track(Surface, u64, String),
    Command(Surface, u64, String, Action),
    Poll(u64),
}

impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CLI workbench recovery event")
    }
}

#[derive(Clone)]
pub(crate) struct Snapshot {
    pub(super) recovery: Option<CliWorkbenchRecovery>,
    pub(super) live: Vec<CliWorkbenchSession>,
    pub(super) error: Option<Code>,
    pub(super) retry_discovery: Option<bool>,
}

pub(super) async fn supported_targets(client: &GatewayClient, project: &str) -> Vec<CliWorkbenchTarget> {
    client
        .cli_workbench_recovery(project)
        .await
        .map(|snapshot| snapshot.supported_targets)
        .unwrap_or_default()
}

impl State {
    pub(super) fn bind(&mut self, scope: Scope) {
        if self.scope.as_ref() != Some(&scope) {
            *self = Self {
                account_ready: self.account_ready,
                generation: self.generation.wrapping_add(1),
                scope: Some(scope),
                ..Self::default()
            };
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn invalidate_account(&mut self) {
        *self = Self {
            account_ready: self.account_ready,
            generation: self.generation.wrapping_add(1),
            ..Self::default()
        };
    }

    pub(super) fn begin_catalog(&mut self) -> bool {
        if !self.account_ready || self.catalog_requested {
            return false;
        }
        self.catalog_requested = true;
        true
    }

    pub(super) fn accepts(&self, scope: &Scope, generation: u64) -> bool {
        self.scope.as_ref() == Some(scope) && self.generation == generation
    }
}

fn message(event: Event) -> Message {
    Message::CliWorkbench(super::Event::Recovery(event))
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn account_updated(
    app: &mut App,
    loaded: Option<bool>,
    identity_changed: bool,
) -> Task<Message> {
    let round = &mut app.cli_workbench.recovery_round;
    if identity_changed {
        round.invalidate_account();
        refresh_terminal_scope(app);
        for state in [&mut app.cli_workbench, &mut app.app_terminal, &mut app.terminal_ssh] {
            for project in state.projects.values_mut() {
                project.recovery_pending = false;
            }
        }
    }
    if let Some(loaded) = loaded.or(identity_changed.then_some(true)) {
        app.cli_workbench.recovery_round.account_ready = loaded;
    }
    if app.cli_workbench.recovery_round.account_ready {
        return Task::done(Message::GatewayHealthTick);
    }
    for state in [&mut app.cli_workbench, &mut app.app_terminal] {
        state.recovery_discovering = false;
    }
    fill_selected_shell(app)
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn prepare_startup(app: &mut App) {
    let endpoint = crate::app::config::gateway_client_endpoint();
    if cfg!(target_os = "macos") && endpoint.is_loopback() {
        for state in [&mut app.cli_workbench, &mut app.app_terminal] {
            super::update::bind_scope(state);
            state.recovery_discovering = true;
        }
    }
}

pub(in crate::app) fn endpoint_changed(app: &mut App) {
    let endpoint = crate::app::config::gateway_client_endpoint();
    app.cli_workbench.recovery_round.bind(Scope(endpoint));
    refresh_terminal_scope(app);
}

fn refresh_terminal_scope(app: &mut App) {
    if super::update::bind_scope(&mut app.terminal_ssh) {
        app.terminal_ssh.terminal_directory = None;
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn gateway_ready(app: &mut App) -> Task<Message> {
    if app.shutdown_requested {
        return Task::none();
    }
    let endpoint = crate::app::config::gateway_client_endpoint();
    if !cfg!(target_os = "macos") || !endpoint.is_loopback() {
        return Task::none();
    }
    let round = &mut app.cli_workbench.recovery_round;
    round.bind(Scope(endpoint.clone()));
    let Ok(client) = GatewayClient::new(endpoint) else { return Task::none() };
    if round.begin_catalog() {
        let generation = round.generation;
        let visible = Surface::from_screen(app.navigation_tabs.screen);
        let mut tasks = Vec::new();
        for state in [&mut app.cli_workbench, &mut app.app_terminal] {
            let changed = super::update::bind_scope(state);
            state.recovery_discovering = true;
            if changed
                && visible == Some(state.surface)
                && let Some(id) = app.main_window_id
            {
                let surface = state.surface;
                tasks.push(
                    super::update::reload_projects(state, id)
                        .map(move |message| surface.route_message(message)),
                );
            }
        }
        tasks.push(Task::perform(
            async move { client.cli_workbench_project_catalog().await },
            move |result| message(Event::Catalog(generation, result)),
        ));
        return Task::batch(tasks);
    }
    if app.cli_workbench.recovery_discovering {
        return Task::none();
    }
    let projects = round
        .tracked
        .union(&round.retry_discovery)
        .map(|project| {
            let action = round.retry_discovery.contains(project).then_some(Action::Automatic);
            (project.clone(), action)
        })
        .collect::<Vec<_>>();
    Task::batch(
        projects
            .into_iter()
            .map(|(project, action)| request(app, &client, project, action))
            .collect::<Vec<_>>(),
    )
}

fn reserve_project(app: &mut App, project: &str) -> bool {
    if !app.cli_workbench.recovery_round.pending.insert(project.to_owned()) {
        return false;
    }
    for state in [&mut app.cli_workbench, &mut app.app_terminal, &mut app.terminal_ssh] {
        if let Some(project) = state.projects.get_mut(project) {
            project.recovery_pending = true;
        }
    }
    true
}

fn request(
    app: &mut App,
    client: &GatewayClient,
    project: String,
    action: Option<Action>,
) -> Task<Message> {
    if !reserve_project(app, &project) {
        return Task::none();
    }
    let generation = app.cli_workbench.recovery_round.generation;
    let client = client.clone();
    Task::perform(
        async move {
            let result = load(&client, &project, action).await;
            (project, result)
        },
        move |(project, result)| message(Event::Snapshot(generation, project, result)),
    )
}

pub(super) async fn load(
    client: &GatewayClient,
    project: &str,
    action: Option<Action>,
) -> Snapshot {
    let automatic = matches!(action, Some(Action::Automatic));
    let mut error = None;
    let mut retry_discovery = false;
    let mut recovery = if automatic || action.is_none() {
        match client.cli_workbench_recovery(project).await {
            Ok(snapshot) => Some(snapshot),
            Err(failure) => {
                // Retry discovery after a transient failure only if no automatic POST was sent.
                retry_discovery = automatic
                    && matches!(
                        failure.code,
                        Code::Disconnected
                            | Code::GatewayFailure
                            | Code::Unavailable
                            | Code::TimedOut
                    );
                None
            }
        }
    } else {
        None
    };
    let apply = !automatic
        || recovery.as_ref().is_some_and(|snapshot| {
            snapshot
                .sessions
                .iter()
                .any(|record| record.auto_resume && record.status != Status::Stopped)
        });
    if let Some(action) = action.filter(|_| apply) {
        match client.cli_workbench_apply_recovery(project, &action).await {
            Ok(updated) => recovery = Some(updated),
            Err(failure) => {
                if !automatic {
                    error = Some(failure.code);
                }
                if let Ok(updated) = client.cli_workbench_recovery(project).await {
                    recovery = Some(updated);
                }
            }
        }
    }
    let live = if recovery.as_ref().is_some_and(|snapshot| {
        snapshot.sessions.iter().any(|record| {
            matches!(record.status, Status::Attached | Status::Starting | Status::Reopened)
                || record.reason == Some(Reason::ConfirmationUnavailable)
        })
    }) {
        client.cli_workbench_list(project).await.unwrap_or_default()
    } else {
        Vec::new()
    };
    Snapshot { recovery, live, error, retry_discovery: automatic.then_some(retry_discovery) }
}

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    if app.shutdown_requested {
        return Task::none();
    }
    let endpoint = crate::app::config::gateway_client_endpoint();
    let scope = Scope(endpoint.clone());
    let round = &app.cli_workbench.recovery_round;
    let generation = match &event {
        Event::Catalog(generation, _)
        | Event::Snapshot(generation, ..)
        | Event::Poll(generation) => *generation,
        Event::Track(surface, origin, _) | Event::Command(surface, origin, ..) => {
            let state = surface.state(app);
            if state.scope.as_ref() != Some(&scope) || state.scope_generation != *origin {
                return Task::none();
            }
            round.generation
        }
    };
    if !round.accepts(&scope, generation) {
        return Task::none();
    }
    let Ok(client) = GatewayClient::new(endpoint) else { return Task::none() };
    match event {
        Event::Catalog(_, result) => {
            for state in [&mut app.cli_workbench, &mut app.app_terminal] {
                state.recovery_discovering = false;
            }
            let Ok(catalog) = result else {
                app.cli_workbench.recovery_round.catalog_requested = false;
                return fill_selected_shell(app);
            };
            let projects = catalog
                .into_iter()
                .filter(|project| {
                    app.workbench_projects
                        .active_removed()
                        .is_none_or(|paths| !paths.contains(&project.directory))
                })
                .collect::<Vec<_>>();
            for state in [&mut app.cli_workbench, &mut app.app_terminal, &mut app.terminal_ssh] {
                super::update::bind_scope(state);
                for entry in &projects {
                    state.projects.entry(entry.id.clone()).or_insert_with(|| {
                        Project::new(entry.name.clone(), entry.directory.clone())
                    });
                }
            }
            let projects = projects
                .into_iter()
                .map(|project| project.id)
                .filter(|project| reserve_project(app, project))
                .collect::<Vec<_>>();
            let requests = stream::iter(projects)
                .map(move |project| {
                    let client = client.clone();
                    async move {
                        let snapshot = load(&client, &project, Some(Action::Automatic)).await;
                        message(Event::Snapshot(generation, project, snapshot))
                    }
                })
                .buffer_unordered(4);
            let (task, handle) = Task::stream(requests).abortable();
            app.cli_workbench.recovery_round._automatic_task = Some(handle.abort_on_drop());
            Task::batch([task, fill_selected_shell(app)])
        }
        Event::Snapshot(_, project, snapshot) => {
            let round = &mut app.cli_workbench.recovery_round;
            if !round.pending.remove(&project) {
                return Task::none();
            }
            let refresh = round.refresh_after_pending.remove(&project);
            match snapshot.retry_discovery {
                Some(true) => {
                    round.retry_discovery.insert(project.clone());
                }
                Some(false) => {
                    round.retry_discovery.remove(&project);
                }
                None => {}
            }
            if let Some(recovery) = &snapshot.recovery {
                if recovery.sessions.is_empty() {
                    round.tracked.remove(&project);
                } else {
                    round.tracked.insert(project.clone());
                }
            }
            let mut starting = false;
            for state in [&mut app.cli_workbench, &mut app.app_terminal, &mut app.terminal_ssh] {
                if state.scope.as_ref() == Some(&scope) {
                    starting |= apply_snapshot(state, &project, &snapshot);
                }
            }
            let round = &mut app.cli_workbench.recovery_round;
            let poll = if starting && !round.poll_scheduled {
                round.poll_scheduled = true;
                Task::perform(
                    async { tokio::time::sleep(std::time::Duration::from_secs(2)).await },
                    move |()| message(Event::Poll(generation)),
                )
            } else {
                Task::none()
            };
            let error = snapshot.error.map_or_else(Task::none, |_| {
                app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "终端会话恢复操作失败",
                    vec![],
                )
            });
            let follow_up =
                if refresh { request(app, &client, project, None) } else { Task::none() };
            Task::batch([fill_selected_shell(app), poll, error, follow_up])
        }
        Event::Track(_, _, project) => {
            let round = &mut app.cli_workbench.recovery_round;
            round.tracked.insert(project.clone());
            if app.cli_workbench.recovery_discovering {
                return Task::none();
            }
            if round.pending.contains(&project) {
                round.refresh_after_pending.insert(project);
                return Task::none();
            }
            request(app, &client, project, None)
        }
        Event::Command(_, _, project, action) => request(app, &client, project, Some(action)),
        Event::Poll(_) => {
            let round = &mut app.cli_workbench.recovery_round;
            round.poll_scheduled = false;
            let waiting = round
                .tracked
                .iter()
                .filter(|project| {
                    app.cli_workbench.projects.get(*project).is_some_and(|state| {
                        state.tabs.values().any(|tab| {
                            tab.recovery
                                .as_ref()
                                .is_some_and(|record| record.status == Status::Starting)
                        })
                    })
                })
                .cloned()
                .collect::<Vec<_>>();
            Task::batch(
                waiting
                    .into_iter()
                    .map(|project| request(app, &client, project, None))
                    .collect::<Vec<_>>(),
            )
        }
    }
}

fn fill_selected_shell(app: &mut App) -> Task<Message> {
    if app.navigation_panels.show_system_settings {
        return Task::none();
    }
    let Some(id) = app.main_window_id else { return Task::none() };
    let Some(surface) = Surface::from_screen(app.navigation_tabs.screen) else {
        return Task::none();
    };
    let state = match surface {
        Surface::Workbench => &mut app.cli_workbench,
        Surface::AppTerminal => &mut app.app_terminal,
        Surface::Terminal => return Task::none(),
    };
    super::update::start_default_shell(state, id, true)
        .map(move |message| surface.route_message(message))
}

pub(super) fn apply_snapshot(state: &mut Workbench, project_id: &str, snapshot: &Snapshot) -> bool {
    let Some(project) = state.projects.get_mut(project_id) else { return false };
    project.recovery_pending = false;
    let Some(recovery) = &snapshot.recovery else { return false };
    if recovery.sessions.is_empty() {
        return false;
    }
    if state.surface == Surface::Terminal
        && !recovery.sessions.iter().any(|record| {
            record.target == super::update::native_codex_target()
                && state.workspace.tracks_session(project_id, project, &record.id)
        })
    {
        return false;
    }
    state.workspace.restore_project(project_id, project);
    if state.surface != Surface::Terminal && !snapshot.live.is_empty() {
        project.disconnected = false;
    }
    let mut starting = false;
    for record in recovery.sessions.iter().filter(|record| record.project_id == project_id) {
        let visible = match (&record.target, state.surface) {
            (CliWorkbenchTarget::NativeCli { app_id }, Surface::Terminal) => {
                app_id == super::CODEX_APP_ID
                    && state.workspace.tracks_session(project_id, project, &record.id)
            }
            (CliWorkbenchTarget::NativeCli { .. }, _) => true,
            (
                CliWorkbenchTarget::ManagedCodex { .. } | CliWorkbenchTarget::Acp { .. },
                Surface::Workbench,
            ) => true,
            _ => false,
        };
        if !visible || state.workspace.is_dismissed(project_id, &record.id)
            || (record.status == Status::Stopped && !project.tabs.contains_key(&record.id))
        {
            continue;
        }
        let live = snapshot.live.iter().find(|session| {
            session.id == record.id
                && session.project_id == record.project_id
                && session.target == record.target
                && state.surface.includes_session(session)
                && !matches!(
                    session.state,
                    Process::Disconnected | Process::Exited | Process::Stopping
                )
        });
        if live.is_some() {
            project.disconnected = false;
        }
        starting |= record.status == Status::Starting;
        let hidden = state.workspace.is_hidden(project_id, &record.id);
        project.merge_recovery(record, live, hidden);
    }
    state.close_stale_agent_menu();
    state.epoch = state.epoch.wrapping_add(1);
    starting
}

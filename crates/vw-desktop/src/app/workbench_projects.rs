use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use desktop_terminal::workspace::{read_json, write_json};
use desktop_workspace::views::modals::recent_project_remove;
use iced::widget::pane_grid::ResizeEvent;
use iced::{Element, Point, Task};
use sha2::{Digest, Sha256};
use vw_api_project::{GetProjectResponse, ProjectDto};
use vw_api_types::cli_workbench::CliWorkbenchProject;
use vw_gateway_client::{GatewayClient, GatewayEndpoint};

use crate::app::message::{ProjectMessage, TaskBoardMessage, project, task_board};
use crate::app::project_order::ProjectList;
use crate::app::state::ToastKind;
use crate::app::{App, Message, RecentProjectMeta, Screen};

type RemovedProjects = BTreeMap<String, BTreeSet<String>>;

#[derive(Clone, Copy)]
pub(crate) enum AddDestination {
    Catalog,
    Chat,
    TaskBoard,
}

#[derive(Clone)]
pub(crate) enum Event {
    OpenMenu(ProjectList, Option<String>, String, Point),
    CloseMenu,
    TogglePin,
    MoveUp,
    MoveDown,
    CopyPath,
    Edit,
    EditLoaded(u64, Result<GetProjectResponse, String>),
    Remove,
    RemoveCanceled,
    RemoveConfirmed(String),
    Add(ProjectList),
    Added {
        scope: String,
        from_picker: bool,
        destination: AddDestination,
        result: Result<Option<(ProjectDto, String)>, String>,
    },
    RefreshTerminal,
    RefreshTaskBoard,
    ResizeTerminalSidebar(ResizeEvent),
    CatalogLoaded(u64, String, bool, Result<Vec<CliWorkbenchProject>, String>),
    SearchOpened(ProjectList),
    SearchChanged(ProjectList, String),
    SearchClosed(ProjectList),
    SwitcherExpanded(Screen, bool),
    SwitchSurface(Screen, super::project_switcher::Destination),
}

pub(crate) const SEARCH_INPUT: &str = "workbench-project-search";

impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Workbench project event")
    }
}

pub(crate) struct Menu {
    pub(crate) directory: String,
    pub(crate) point: Point,
    id: Option<String>,
    list: ProjectList,
    scope: String,
}

pub(crate) struct Search {
    list: ProjectList,
    pub(crate) query: String,
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) menu: Option<Menu>,
    pub(crate) adding: bool,
    search: Option<Search>,
    pub(super) switcher_screen: Option<Screen>,
    catalog: Option<BTreeMap<String, CliWorkbenchProject>>,
    pub(crate) catalog_loading: bool,
    catalog_request: u64,
    removing: Option<(String, String)>,
    editing: Option<(String, ProjectList, String)>,
    edit_request: u64,
    removed: RemovedProjects,
    storage: Option<PathBuf>,
    active_scope: String,
}

impl State {
    pub(crate) fn has_remove_confirmation(&self) -> bool {
        self.removing.is_some()
    }

    pub(crate) fn load() -> Self {
        let storage = if cfg!(test) {
            None
        } else {
            crate::app::project_dirs().map(|dirs| {
                dirs.data_local_dir().join("workbench-layouts").join("removed-projects.json")
            })
        };
        let removed = storage.as_deref().and_then(|path| match read_json(path) {
            Ok(removed) => removed,
            Err(error) => {
                tracing::warn!(kind = ?error.kind(), "failed to read removed workbench projects");
                None
            }
        });
        Self {
            storage,
            removed: removed.unwrap_or_default(),
            active_scope: scope_key(&crate::app::config::gateway_client_endpoint()),
            ..Self::default()
        }
    }

    fn bind_endpoint(&mut self, endpoint: &GatewayEndpoint) -> bool {
        let scope = scope_key(endpoint);
        if self.active_scope != scope {
            self.active_scope = scope;
            self.menu = None;
            self.removing = None;
            self.editing = None;
            self.search = None;
            self.switcher_screen = None;
            self.catalog = None;
            self.catalog_loading = false;
            self.catalog_request = self.catalog_request.wrapping_add(1);
            return true;
        }
        false
    }

    pub(crate) fn removed(&self, endpoint: &GatewayEndpoint) -> Option<&BTreeSet<String>> {
        self.removed.get(&scope_key(endpoint))
    }

    pub(crate) fn active_removed(&self) -> Option<&BTreeSet<String>> {
        self.removed.get(&self.active_scope)
    }

    pub(crate) fn menu(&self, list: ProjectList) -> Option<&Menu> {
        self.menu.as_ref().filter(|menu| menu.list == list)
    }

    pub(crate) fn close_menu(&mut self, list: ProjectList) {
        if self.menu(list).is_some() {
            self.menu = None;
        }
    }

    pub(crate) fn search(&self, list: ProjectList) -> Option<&Search> {
        self.search.as_ref().filter(|search| search.list == list)
    }

    pub(crate) fn catalog(&self) -> Option<&BTreeMap<String, CliWorkbenchProject>> {
        self.catalog.as_ref()
    }

    fn save(&mut self, removed: RemovedProjects) -> std::io::Result<()> {
        if removed != self.removed {
            if let Some(path) = &self.storage {
                write_json(path, &removed)?;
            }
            self.removed = removed;
        }
        Ok(())
    }
}

fn scope_key(endpoint: &GatewayEndpoint) -> String {
    let tenant = endpoint.tenant_scope();
    let scope = serde_json::json!([
        endpoint.normalized_host(),
        endpoint.port,
        tenant.platform_id(),
        tenant.company_id(),
        endpoint.user_id(),
    ]);
    hex::encode(Sha256::digest(scope.to_string().as_bytes()))
}

pub(crate) fn with_remove_confirmation<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    recent_project_remove::with_recent_project_remove_confirm(
        app.workbench_projects.removing.as_ref().map(|(_, directory)| directory),
        &app.workspace_state.recent_projects,
        &app.workspace_state.recent_projects_edits,
        &app.workspace_state.recent_projects_meta,
        app.general_settings.desktop_locale,
        |event| {
            Message::WorkbenchProjects(match event {
                recent_project_remove::Event::RecentRemoveCanceled => Event::RemoveCanceled,
                recent_project_remove::Event::RecentRemoveConfirmed(path) => {
                    Event::RemoveConfirmed(path)
                }
            })
        },
        base,
    )
}

pub(crate) fn bind_endpoint(app: &mut App, endpoint: &GatewayEndpoint) {
    if app.workbench_projects.bind_endpoint(endpoint) {
        app.task_board.clear_work_project_snapshots();
        if let Some(previous) = app.terminal_project_override.take() {
            let project = app.navigation_tabs.project_path.clone();
            app.replace_project_terminal(Some(previous), project);
        }
        app.workspace_state.recent_projects.clear();
        app.workspace_state.recent_projects_edits.clear();
        app.workspace_state.recent_project_delete_confirm_idx = None;
        app.workspace_state.recent_project_remove_confirm_path = None;
    }
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    match event {
        Event::OpenMenu(list, id, directory, point) if list.is_visible(app) => {
            if list.is_task_board() {
                app.task_board.task_board_context_menu = None;
                app.task_board.work_sidebar_menu = None;
                if list != ProjectList::TaskBoardPicker {
                    app.task_board.work_toolbar_menu = None;
                }
            }
            app.workbench_projects.menu = Some(Menu {
                id,
                directory,
                point,
                list,
                scope: scope_key(&crate::app::config::gateway_client_endpoint()),
            });
        }
        Event::CloseMenu => app.workbench_projects.menu = None,
        event @ (Event::TogglePin | Event::MoveUp | Event::MoveDown) => {
            if let Some(menu) = app.workbench_projects.menu.take()
                && menu.list.is_visible(app)
                && menu.scope == scope_key(&crate::app::config::gateway_client_endpoint())
            {
                if matches!(event, Event::TogglePin) {
                    return super::project_order::toggle_pin(app, menu.list, &menu.directory);
                }
                let (up, down) = super::project_order::neighbors(app, menu.list, &menu.directory);
                let target = if matches!(event, Event::MoveUp) { up } else { down };
                if let Some(target) = target.map(str::to_owned) {
                    return super::project_order::move_to(app, menu.list, &menu.directory, &target);
                }
            }
        }
        Event::CopyPath => {
            if let Some(menu) = app.workbench_projects.menu.take()
                && menu.list.is_visible(app)
                && menu.scope == scope_key(&crate::app::config::gateway_client_endpoint())
            {
                return project::update(app, ProjectMessage::ProjectCopyPathPressed(menu.directory));
            }
        }
        Event::Edit => return edit(app),
        Event::EditLoaded(request, result) if request == app.workbench_projects.edit_request => {
            if let Some((scope, list, path)) = app.workbench_projects.editing.take()
                && list.is_visible(app)
                && scope == scope_key(&crate::app::config::gateway_client_endpoint())
                && app.workbench_projects.removing.is_none()
                && app.project_editor.project_edit_path.is_none()
            {
                match result {
                    Ok(detail) => {
                        let meta = remember_project_metadata(app, &path, &detail.project.name);
                        if let Some(icon) = detail.icon {
                            meta.icon = icon.override_icon;
                            meta.icon_color = icon.color;
                        }
                        meta.worktree_start_command =
                            detail.commands.and_then(|command| command.start);
                        update_recent_labels(app);
                        return project::update(app, ProjectMessage::ProjectEditOpened(path));
                    }
                    Err(_) => {
                        return app.show_localized_toast(ToastKind::Error, "读取项目失败", vec![]);
                    }
                }
            }
        }
        Event::Remove => {
            if let Some(menu) = app.workbench_projects.menu.take()
                && menu.list.is_visible(app)
                && menu.scope == scope_key(&crate::app::config::gateway_client_endpoint())
                && !desktop_workspace::projects::is_builtin_workspace_project(&menu.directory)
            {
                if menu.list.is_task_board() {
                    app.task_board.work_toolbar_menu = None;
                }
                app.workbench_projects.removing = Some((menu.scope, menu.directory));
            }
        }
        Event::RemoveCanceled => app.workbench_projects.removing = None,
        Event::RemoveConfirmed(path) => return remove(app, path),
        Event::Add(list) if list.is_visible(app) => {
            let destination = match list {
                ProjectList::Terminal => AddDestination::Catalog,
                list if list.is_task_board() => AddDestination::TaskBoard,
                _ => AddDestination::Chat,
            };
            return pick_folder(app, destination);
        }
        Event::Added { scope, from_picker, destination, result } => {
            if from_picker {
                app.workbench_projects.adding = false;
            }
            if scope != scope_key(&crate::app::config::gateway_client_endpoint()) {
                return Task::none();
            }
            let (project, picked) = match result {
                Ok(Some(selection)) => selection,
                Ok(None) => return Task::none(),
                Err(_) => return app.show_localized_toast(ToastKind::Error, "添加项目失败", vec![]),
            };
            let path = project.directory.clone();
            if restore_projects(app, &[&picked, &path]).is_err() {
                return app.show_localized_toast(ToastKind::Error, "添加项目失败", vec![]);
            }
            remember_project_metadata(app, &path, &project.name);
            crate::app::projects::save_recent_projects_meta_background(
                app.workspace_state.recent_projects_meta.clone(),
            );
            match destination {
                AddDestination::Catalog => return refresh_lists(app),
                AddDestination::TaskBoard => {
                    let list = ProjectList::Page(Screen::TaskBoard);
                    let open = if list.is_visible(app) {
                        if app
                            .workbench_projects
                            .search
                            .as_ref()
                            .is_some_and(|search| search.list.is_task_board())
                        {
                            app.workbench_projects.search = None;
                        }
                        task_board::update(app, TaskBoardMessage::OpenWorkProject(path))
                    } else {
                        Task::none()
                    };
                    return Task::batch([open, refresh_lists(app)]);
                }
                AddDestination::Chat => {}
            }
            app.navigation_panels.show_system_settings = false;
            app.git.git_diff_fullscreen = false;
            app.git.git_diff_half_fullscreen = false;
            app.navigation_workspace.work_resource_fullscreen = false;
            app.navigation_workspace.work_resource_half_fullscreen = false;
            let refresh = refresh_lists(app);
            let open = if app.navigation_tabs.screen == Screen::Project
                && app.navigation_tabs.project_path.as_deref() == Some(path.as_str())
            {
                Task::none()
            } else {
                project::open_existing_checkout(app, project, path)
            };
            return Task::batch([refresh, open]);
        }
        Event::RefreshTerminal => return refresh_catalog(app, true),
        Event::RefreshTaskBoard if ProjectList::Page(Screen::TaskBoard).is_visible(app) => {
            let endpoint = crate::app::config::gateway_client_endpoint();
            return Task::batch([
                refresh_catalog(app, true),
                super::project_order::ensure_loaded(app, endpoint),
                task_board::update(app, TaskBoardMessage::LoadTasks),
            ]);
        }
        Event::ResizeTerminalSidebar(event) if event.ratio.is_finite() => {
            app
                .terminal_projects_layout
                .resize(event.split, event.ratio.clamp(0.07, 0.65));
        }
        Event::CatalogLoaded(request, scope, show_error, result)
            if request == app.workbench_projects.catalog_request
                && scope == scope_key(&crate::app::config::gateway_client_endpoint()) =>
        {
            app.workbench_projects.catalog_loading = false;
            match result {
                Ok(projects) => {
                    let first_load = app.workbench_projects.catalog.is_none();
                    apply_catalog(app, projects);
                    let inventory = crate::app::message::project_worktrees::catalog_changed(app);
                    if first_load && app.startup_state == crate::app::state::NativeStartupState::Ready
                    {
                        return Task::batch([inventory, crate::app::message::terminal::workspace::reopen(app)]);
                    }
                    return inventory;
                }
                Err(_) if show_error => {
                    return app.show_localized_toast(ToastKind::Error, "读取项目失败", vec![]);
                }
                Err(_) => {}
            }
        }
        Event::SearchOpened(list) if list.is_visible(app) => {
            app.workbench_projects.menu = None;
            app.workbench_projects.search = Some(Search { list, query: String::new() });
            return iced::widget::operation::focus(SEARCH_INPUT);
        }
        Event::SearchChanged(list, query) if list.is_visible(app) => {
            if let Some(search) =
                app.workbench_projects.search.as_mut().filter(|search| search.list == list)
            {
                search.query = query;
                if search.query.is_empty() {
                    return iced::widget::operation::focus(SEARCH_INPUT);
                }
            }
        }
        Event::SearchClosed(list) if app.workbench_projects.search(list).is_some() => {
            app.workbench_projects.search = None;
        }
        Event::SwitcherExpanded(screen, expanded) if screen == app.navigation_tabs.screen => {
            app.workbench_projects.switcher_screen = expanded.then_some(screen);
        }
        Event::SwitchSurface(screen, destination) => {
            return super::project_switcher::navigate(app, screen, destination);
        }
        _ => {}
    }
    Task::none()
}

fn edit(app: &mut App) -> Task<Message> {
    let Some(Menu { id, directory, list, scope, .. }) = app.workbench_projects.menu.take() else {
        return Task::none();
    };
    let endpoint = crate::app::config::gateway_client_endpoint();
    if !list.is_visible(app) || scope != scope_key(&endpoint) {
        return Task::none();
    }
    let list = if list.is_task_board() {
        app.task_board.work_toolbar_menu = None;
        ProjectList::Page(Screen::TaskBoard)
    } else {
        list
    };
    app.workbench_projects.edit_request = app.workbench_projects.edit_request.wrapping_add(1);
    app.workbench_projects.editing = None;
    let Some(id) = id else {
        return project::update(app, ProjectMessage::ProjectEditOpened(directory));
    };
    let request = app.workbench_projects.edit_request;
    app.workbench_projects.editing = Some((scope, list, directory));
    Task::perform(
        async move {
            let client = GatewayClient::new(endpoint)?;
            let scope = vw_api_transport::id::ProjectScope::new(
                client.endpoint().tenant_scope().clone(),
                id.as_str().into(),
            )
            .map_err(|error| error.to_string())?;
            gateway_project::GatewayProjectClient::new(client.transport().clone())
                .project_get(&scope)
                .await
        },
        move |result| Message::WorkbenchProjects(Event::EditLoaded(request, result)),
    )
}

pub(crate) fn open_dropped_directory(app: &mut App, path: &str) -> Option<Task<Message>> {
    if !std::path::Path::new(path).is_dir() {
        return None;
    }
    app.file_tree_interaction.clear_drag();
    Some(open_directory(app, path.to_owned()))
}

pub(crate) fn pick_project_folder(app: &mut App) -> Task<Message> {
    pick_folder(app, AddDestination::Chat)
}

fn pick_folder(app: &mut App, destination: AddDestination) -> Task<Message> {
    if app.workbench_projects.adding {
        Task::none()
    } else {
        add(app, None, destination)
    }
}

pub(crate) fn open_directory(app: &mut App, directory: String) -> Task<Message> {
    add(app, Some(directory), AddDestination::Chat)
}

pub(crate) fn register_directory(app: &mut App, directory: String) -> Task<Message> {
    add(app, Some(directory), AddDestination::Catalog)
}

fn add(app: &mut App, directory: Option<String>, destination: AddDestination) -> Task<Message> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    if !crate::app::config::is_native_loopback_gateway(&endpoint) {
        return app.show_localized_toast(ToastKind::Error, "远程网关不支持选择本机目录。", vec![]);
    }
    let from_picker = directory.is_none();
    if from_picker {
        app.workbench_projects.adding = true;
    }
    let scope = scope_key(&endpoint);
    Task::perform(
        async move {
            let directory = match directory {
                Some(directory) => directory,
                None => {
                    let Some(folder) = rfd::AsyncFileDialog::new().pick_folder().await else {
                        return Ok(None);
                    };
                    folder.path().to_str().ok_or("Invalid project path")?.to_owned()
                }
            };
            let client = GatewayClient::new(endpoint)?;
            let project = desktop_workspace::project_message::gateway::resolve_gateway_project(
                &client,
                client.endpoint().tenant_scope(),
                &directory,
            )
            .await?;
            Ok(Some((project, directory)))
        },
        move |result| Message::WorkbenchProjects(Event::Added { scope, from_picker, destination, result }),
    )
}

fn remove(app: &mut App, path: String) -> Task<Message> {
    let scope = scope_key(&crate::app::config::gateway_client_endpoint());
    if !app
        .workbench_projects
        .removing
        .as_ref()
        .is_some_and(|(owner, directory)| owner == &scope && directory == &path)
    {
        app.workbench_projects.removing = None;
        return Task::none();
    }
    if hide_project(app, &path).is_err() {
        return app.show_localized_toast(ToastKind::Error, "移除项目失败", vec![]);
    }
    app.workbench_projects.removing = None;
    Task::batch([
        project::update(app, ProjectMessage::RecentRemoveConfirmed(path)),
        refresh_lists(app),
    ])
}

pub(crate) fn hide_project(app: &mut App, path: &str) -> std::io::Result<()> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    bind_endpoint(app, &endpoint);
    if app.workbench_projects.active_removed().is_some_and(|paths| paths.contains(path)) {
        return Ok(());
    }
    let mut removed = app.workbench_projects.removed.clone();
    removed.entry(app.workbench_projects.active_scope.clone()).or_default().insert(path.to_owned());
    app.workbench_projects.save(removed)?;
    if let Some(projects) = &mut app.workbench_projects.catalog {
        projects.remove(path);
    }
    app.task_board.work_project_snapshots.retain(|project| project.directory != path);
    super::cli_workbench::remove_project(app, path);
    super::git_workbench::remove_project(app, path);
    if app.terminal_project_override.as_deref() == Some(path) {
        if let Some(directory) = app.navigation_tabs.project_path.clone() {
            app.select_terminal_project(directory);
        } else {
            app.terminal_project_override = None;
            app.replace_project_terminal(Some(path.to_owned()), None);
        }
    }
    Ok(())
}

pub(crate) fn restore_projects(app: &mut App, directories: &[&str]) -> std::io::Result<()> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    bind_endpoint(app, &endpoint);
    let state = &mut app.workbench_projects;
    if state.active_removed().is_none_or(|paths| !directories.iter().any(|path| paths.contains(*path))) {
        return Ok(());
    }
    let mut removed = state.removed.clone();
    if let Some(paths) = removed.get_mut(&state.active_scope) {
        for path in directories {
            paths.remove(*path);
        }
        if paths.is_empty() {
            removed.remove(&state.active_scope);
        }
    }
    state.save(removed)
}

pub(crate) fn refresh_lists(app: &mut App) -> Task<Message> {
    Task::batch([
        super::cli_workbench::refresh_projects(app),
        super::git_workbench::projects_changed(app),
        refresh_catalog(app, false),
    ])
}

pub(crate) fn ensure_project_catalog(app: &mut App) -> Task<Message> {
    bind_endpoint(app, &crate::app::config::gateway_client_endpoint());
    if app.workbench_projects.catalog.is_some() || app.workbench_projects.catalog_loading {
        return Task::none();
    }
    refresh_catalog(app, false)
}

pub(crate) fn refresh_catalog(app: &mut App, show_error: bool) -> Task<Message> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    bind_endpoint(app, &endpoint);
    let state = &mut app.workbench_projects;
    state.catalog_request = state.catalog_request.wrapping_add(1);
    state.catalog_loading = true;
    let request = state.catalog_request;
    let scope = state.active_scope.clone();
    Task::perform(
        async move { GatewayClient::new(endpoint)?.cli_workbench_project_catalog().await },
        move |result| Message::WorkbenchProjects(Event::CatalogLoaded(request, scope, show_error, result)),
    )
}

fn apply_catalog(app: &mut App, projects: Vec<CliWorkbenchProject>) {
    let mut by_directory = BTreeMap::new();
    let mut paths = Vec::new();
    for project in projects {
        let path = project.directory.clone();
        if path.trim().is_empty()
            || by_directory.contains_key(&path)
            || app.workbench_projects.active_removed().is_some_and(|removed| removed.contains(&path))
        {
            continue;
        }
        remember_project_metadata(app, &path, &project.name);
        paths.push(path.clone());
        by_directory.insert(path, project);
    }
    if app.workspace_state.recent_projects != paths {
        app.workspace_state.recent_project_delete_confirm_idx = None;
    }
    app.workspace_state.recent_projects = paths;
    update_recent_labels(app);
    app.workbench_projects.catalog = Some(by_directory);
}

fn remember_project_metadata<'a>(
    app: &'a mut App,
    path: &str,
    name: &str,
) -> &'a mut RecentProjectMeta {
    let meta = &mut app.workspace_state.recent_projects_meta;
    if let Some(index) = meta.iter().position(|entry| entry.path == path) {
        name.clone_into(&mut meta[index].name);
        return &mut meta[index];
    }
    meta.push(RecentProjectMeta {
        path: path.to_owned(),
        name: name.to_owned(),
        task_board_settings: None,
        session_auto_refresh: crate::app::state::default_recent_project_session_auto_refresh(),
        session_refresh_interval_seconds:
            crate::app::state::default_recent_project_session_refresh_interval_seconds(),
        icon: None,
        icon_color: None,
        worktree_start_command: None,
    });
    meta.last_mut().expect("metadata was inserted")
}

fn update_recent_labels(app: &mut App) {
    let workspace = &mut app.workspace_state;
    workspace.recent_projects_edits = desktop_workspace::projects::recent_project_labels(
        &workspace.recent_projects,
        &workspace.recent_projects_meta,
    );
}

#[cfg(test)]
#[path = "workbench_projects_tests.rs"]
mod tests;

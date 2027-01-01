use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use chrono::NaiveDate;
use desktop_terminal::workspace::{read_json, write_json};
use desktop_task_board::work_views::{WorkProjectMember, WorkProjectProperty};
use desktop_workspace::views::modals::recent_project_remove;
use iced::widget::pane_grid::ResizeEvent;
use iced::{Element, Point, Task};
use sha2::{Digest, Sha256};
use vw_api_project::{
    GetProjectResponse, ProjectDto, RegisterWorkProjectRequest, WorkProjectProperties,
    WorkProjectPropertyChange,
};
use vw_api_types::cli_workbench::CliWorkbenchProject;
use vw_gateway_client::{GatewayClient, GatewayEndpoint};

use crate::app::components::system_settings::task_settings;
use crate::app::message::{ProjectMessage, TaskBoardMessage, project, task_board};
use crate::app::project_order::ProjectList;
use crate::app::state::{LayoutMode, ToastKind, WorkspaceMode};
use crate::app::{App, Message, RecentProjectMeta, Screen};

type RemovedProjects = BTreeMap<String, BTreeSet<String>>;

#[derive(Clone, Copy)]
pub(crate) enum AddDestination {
    Catalog,
    Chat,
    TaskBoard,
    TaskSettings,
}

#[derive(Clone)]
pub(crate) enum Event {
    OpenMenu(ProjectList, Option<String>, String, Point),
    CloseMenu,
    TogglePin,
    MoveUp,
    MoveDown,
    CopyPath,
    OpenDirectory,
    Edit,
    EditLoaded(u64, Result<GetProjectResponse, String>),
    Remove,
    RemoveCanceled,
    RemoveConfirmed(String),
    Add(ProjectList),
    NewProjectFolderPicked {
        scope: String,
        result: Result<Option<String>, String>,
    },
    NewProjectMemberLoaded(u64, Option<WorkProjectMember>),
    NewProjectEdit(Option<WorkProjectProperty>),
    NewProjectLeadSearch(String),
    NewProjectProperty(WorkProjectPropertyChange),
    NewProjectShiftCalendar(i32),
    NewProjectCancel,
    NewProjectSubmit,
    NewProjectRegistered(u64, Result<ProjectDto, String>),
    Added {
        scope: String,
        from_picker: bool,
        destination: AddDestination,
        result: Result<Option<(ProjectDto, String)>, String>,
    },
    RefreshTerminal,
    RefreshTaskBoard,
    RefreshTaskSettings,
    RefreshWorkspace,
    WorkspacePickerChanged(bool),
    InlineProjectPickerChanged(bool),
    WorkspaceProjectSelected(String),
    ResizeTerminalSidebar(ResizeEvent),
    ResizeTaskSettingsSidebar(ResizeEvent),
    ToggleTaskSettingsSidebar,
    CatalogLoaded(u64, String, bool, Result<Vec<CliWorkbenchProject>, String>),
    SearchOpened(ProjectList),
    SearchChanged(ProjectList, String),
    SearchClosed(ProjectList),
    SwitcherExpanded(Screen, bool),
    SwitchSurface(Screen, super::project_switcher::Destination),
}

pub(crate) const SEARCH_INPUT: &str = "workbench-project-search";
pub(crate) const NEW_PROJECT_LEAD_INPUT: &str = "new-work-project-lead";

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

pub(crate) struct NewWorkProject {
    scope: String,
    generation: u64,
    pub(crate) directory: String,
    pub(crate) properties: WorkProjectProperties,
    pub(crate) calendar_month: Option<NaiveDate>,
    pub(crate) member: Option<WorkProjectMember>,
    pub(crate) fallback_member: String,
    pub(crate) editor: Option<WorkProjectProperty>,
    pub(crate) search: String,
    pub(crate) saving: bool,
    pub(crate) error: Option<String>,
}

struct WorkspacePicker {
    mode: WorkspaceMode,
    path: String,
    inline: bool,
    window_id: Option<iced::window::Id>,
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) menu: Option<Menu>,
    pub(crate) adding: bool,
    pub(crate) task_settings_editor_open: bool,
    pub(crate) new_project: Option<NewWorkProject>,
    new_project_generation: u64,
    search: Option<Search>,
    workspace_picker: Option<WorkspacePicker>,
    pub(super) switcher_screen: Option<(iced::window::Id, Screen)>,
    pub(super) linked_directory: Option<String>,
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
            self.new_project = None;
            self.search = None;
            self.workspace_picker = None;
            self.switcher_screen = None;
            self.linked_directory = None;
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

    pub(super) fn linked_directory(&self) -> Option<&str> {
        self.linked_directory.as_deref().filter(|_| {
            self.active_scope == scope_key(&crate::app::config::gateway_client_endpoint())
        })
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
            Message::WorkbenchProjects(Box::new(match event {
                recent_project_remove::Event::RecentRemoveCanceled => Event::RemoveCanceled,
                recent_project_remove::Event::RecentRemoveConfirmed(path) => {
                    Event::RemoveConfirmed(path)
                }
            }))
        },
        base,
    )
}

pub(crate) fn bind_endpoint(app: &mut App, endpoint: &GatewayEndpoint) {
    if app.workbench_projects.bind_endpoint(endpoint) {
        app.project_order.cancel_drag(ProjectList::WorkspacePicker);
        app.project_order.cancel_drag(ProjectList::GitWorkbenchPicker);
        app.git_workbench.set_project_picker_open(false);
        app.task_board.clear_work_project_snapshots();
        let reset = |app: &mut App| {
            app.workbench_projects.linked_directory = None;
            if let Some(previous) = app.terminal_project_override.take() {
                let project = app.navigation_tabs.project_path.clone();
                app.replace_project_terminal(Some(previous), project);
            }
        };
        reset(app);
        for id in app.main_windows.ordered_ids().to_vec() {
            if Some(id) != app.main_windows.active_id() {
                app.with_window_context(id, reset);
            }
        }
        app.workspace_state.recent_projects.clear();
        app.workspace_state.recent_projects_edits.clear();
        app.workspace_state.recent_project_delete_confirm_idx = None;
        app.workspace_state.recent_project_remove_confirm_path = None;
    }
}

pub(super) fn project_switch_rejection(app: &mut App, directory: &str) -> Option<Task<Message>> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    if app.workbench_projects.removed(&endpoint).is_some_and(|paths| paths.contains(directory)) {
        return Some(Task::none());
    }
    super::git_workbench::project_switch_blocked(app, directory).then(|| {
        app.show_localized_toast(ToastKind::Error, "Git 工作台有正在进行的操作", vec![])
    })
}

pub(super) fn link_project(app: &mut App, directory: &str) -> Task<Message> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    bind_endpoint(app, &endpoint);
    app.workbench_projects.linked_directory = Some(directory.to_owned());
    let terminal = if endpoint.is_loopback()
        && super::project_switcher::terminal_directory_available(app, directory)
    {
        let visible = app.terminal.is_visible;
        let fullscreen = app.terminal.is_fullscreen;
        let focused = app.focus_area == super::FocusArea::Terminal;
        let changed = app.select_terminal_project(directory.to_owned());
        app.terminal_project_override = Some(directory.to_owned());
        if changed {
            app.terminal.set_visible(visible);
            app.terminal.set_fullscreen(visible && fullscreen);
            if visible {
                app.terminal.ensure_default_terminal(Some(PathBuf::from(directory)));
                app.terminal.apply_app_theme(&app.appearance.app_theme);
            }
        }
        let focus = if changed && visible && focused {
            super::message::terminal::event::focus_active_terminal(app)
        } else {
            Task::none()
        };
        Task::batch([focus, super::message::terminal::reap_retired_task(app)])
    } else {
        Task::none()
    };
    Task::batch([
        super::git_workbench::select_directory(app, directory),
        super::cli_workbench::select_directory(app, directory),
        terminal,
    ])
}

pub(super) fn select_project_from_terminal(app: &mut App, path: &str) -> Task<Message> {
    if let Some(rejection) = project_switch_rejection(app, path) {
        return rejection;
    }
    let linked = link_project(app, path);
    let chat = if app.navigation_tabs.screen == Screen::Project
        && !app.navigation_panels.show_system_settings
        && super::message::view::panel::tabs::active_work_resource_tab(app).is_none()
        && app.navigation_tabs.project_path.as_deref() != Some(path)
    {
        close_workspace_picker(app);
        project::update(app, ProjectMessage::OpenRecentPressed(path.to_owned()))
    } else {
        Task::none()
    };
    Task::batch([linked, chat, super::project_switcher::show_project_terminal_panel(app)])
}

pub(super) fn workspace_picker_target(app: &App, inline: bool) -> Option<&str> {
    let path = app.navigation_tabs.project_path.as_deref()?;
    if app.navigation_tabs.screen != Screen::Project
        || app.mobile_layout.mode() == LayoutMode::Mobile
        || app.navigation_panels.show_system_settings
        || app.terminal.is_fullscreen
        || app.project_editor.project_edit_path.is_some()
        || app.workbench_projects.has_remove_confirmation()
        || app.input_feedback.error_message.is_some()
        || !super::project_switcher::surface_idle(app)
    {
        return None;
    }
    if inline {
        return (super::views::project::work_resources::preview_visible(app)
            && app.file_manager.file_manager_show_changes
            && app.navigation_tabs.active_preview_path.is_none()
            && !super::git_workbench::git_busy(&app.git)
            && !app.git.show_git_filter_help_modal
            && !app.git.show_git_copy_modal)
            .then_some(path);
    }
    match app.navigation_mode.workspace_mode {
        WorkspaceMode::Work
            if app.navigation_workspace.work_chat_fullscreen
                || app.navigation_workspace.work_resource_fullscreen =>
        {
            None
        }
        WorkspaceMode::Code
            if !app.navigation_panels.show_settings
                && app.workspace_state.hovered_recent_project.as_deref() != Some(path) =>
        {
            None
        }
        _ => Some(path),
    }
}

pub(super) fn workspace_picker_open(app: &App) -> bool {
    app.navigation_mode.code_projects_menu_open || active_workspace_picker(app).is_some()
}

pub(super) fn workspace_picker_open_at(app: &App, inline: bool) -> bool {
    active_workspace_picker(app) == Some(inline)
}

fn active_window_id(app: &App) -> Option<iced::window::Id> {
    app.main_windows.active_id().or(app.main_window_id)
}

fn active_workspace_picker(app: &App) -> Option<bool> {
    let picker = app.workbench_projects.workspace_picker.as_ref()?;
    (picker.window_id == active_window_id(app)
        && picker.mode == app.navigation_mode.workspace_mode
        && workspace_picker_target(app, picker.inline) == Some(picker.path.as_str()))
        .then_some(picker.inline)
}

pub(super) fn rail_picker_changed(app: &mut App) -> Task<Message> {
    app.workbench_projects.workspace_picker = None;
    close_list_controls(app, ProjectList::WorkspacePicker);
    if !app.navigation_mode.code_projects_menu_open {
        return Task::none();
    }
    app.workspace_state.project_tools_menu_path = None;
    Task::batch([
        super::components::workbench_sidebar::reveal_workspace_project(),
        ensure_project_catalog(app),
        super::project_order::ensure_loaded(app, crate::app::config::gateway_client_endpoint()),
    ])
}

pub(super) fn close_workspace_picker(app: &mut App) {
    app.navigation_mode.code_projects_menu_open = false;
    app.workbench_projects.workspace_picker = None;
    close_list_controls(app, ProjectList::WorkspacePicker);
}

pub(super) fn close_list_controls(app: &mut App, list: ProjectList) {
    let state = &mut app.workbench_projects;
    state.close_menu(list);
    if state.search(list).is_some() {
        state.search = None;
    }
    app.project_order.cancel_drag(list);
}

pub(super) fn close_hidden_pickers(app: &mut App) {
    if app.main_windows.is_background_update() {
        return;
    }
    if app.workbench_projects.workspace_picker.is_some() && !workspace_picker_open(app) {
        close_workspace_picker(app);
    }
    if !ProjectList::GitWorkbenchPicker.is_visible(app) {
        app.git_workbench.set_project_picker_open(false);
        close_list_controls(app, ProjectList::GitWorkbenchPicker);
    }
    if !ProjectList::TaskSettings.is_visible(app) {
        close_list_controls(app, ProjectList::TaskSettings);
    }
    if app.project_editor.project_edit_path.is_none() {
        app.workbench_projects.task_settings_editor_open = false;
    }
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    match event {
        Event::OpenMenu(list, id, directory, point) if list.is_visible(app) => {
            if list == ProjectList::Page(Screen::CliWorkbench) {
                app.cli_workbench.close_agent_menu();
            }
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
        event @ (Event::CopyPath | Event::OpenDirectory) => {
            if let Some(menu) = app.workbench_projects.menu.take()
                && menu.list.is_visible(app)
                && menu.scope == scope_key(&crate::app::config::gateway_client_endpoint())
            {
                let message = if matches!(event, Event::OpenDirectory) {
                    ProjectMessage::RecentRevealPressed(menu.directory)
                } else {
                    ProjectMessage::ProjectCopyPathPressed(menu.directory)
                };
                return project::update(app, message);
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
                        return open_editor(app, list, path);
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
                } else if menu.list == ProjectList::GitWorkbenchPicker {
                    app.git_workbench.set_project_picker_open(false);
                }
                app.workbench_projects.removing = Some((menu.scope, menu.directory));
            }
        }
        Event::RemoveCanceled => app.workbench_projects.removing = None,
        Event::RemoveConfirmed(path) => return remove(app, path),
        Event::Add(list) if list.is_visible(app) => {
            if list.is_task_board() {
                return pick_new_work_project(app);
            }
            let destination = match list {
                ProjectList::Terminal => AddDestination::Catalog,
                ProjectList::TaskSettings => AddDestination::TaskSettings,
                _ => AddDestination::Chat,
            };
            if list == ProjectList::WorkspacePicker {
                close_workspace_picker(app);
            } else if list == ProjectList::GitWorkbenchPicker {
                app.git_workbench.set_project_picker_open(false);
                close_list_controls(app, ProjectList::GitWorkbenchPicker);
            }
            return pick_folder(app, destination);
        }
        Event::NewProjectFolderPicked { scope, result } => {
            return open_new_work_project(app, scope, result);
        }
        Event::NewProjectMemberLoaded(generation, member) => {
            if let Some(draft) = app.workbench_projects.new_project.as_mut()
                .filter(|draft| draft.generation == generation)
            {
                draft.member = member;
            }
        }
        Event::NewProjectEdit(editor) => {
            if let Some(draft) = app.workbench_projects.new_project.as_mut().filter(|draft| !draft.saving) {
                draft.editor = editor;
                draft.search.clear();
                draft.calendar_month = match editor {
                    Some(WorkProjectProperty::StartDate) => draft.properties.start_date,
                    Some(WorkProjectProperty::DueDate) => draft.properties.due_date,
                    _ => None,
                };
                if editor == Some(WorkProjectProperty::Lead) {
                    return iced::widget::operation::focus(NEW_PROJECT_LEAD_INPUT);
                }
            }
        }
        Event::NewProjectLeadSearch(query) => {
            if let Some(draft) = app.workbench_projects.new_project.as_mut()
                .filter(|draft| draft.editor == Some(WorkProjectProperty::Lead))
            {
                draft.search = query;
            }
        }
        Event::NewProjectProperty(change) => {
            if let Some(draft) = app.workbench_projects.new_project.as_mut().filter(|draft| !draft.saving) {
                draft.editor = None;
                match draft.properties.clone().apply(change) {
                    Ok(properties) => {
                        draft.properties = properties;
                        draft.error = None;
                    }
                    Err(_) => draft.error = Some("截止日期不能早于开始日期".into()),
                }
            }
        }
        Event::NewProjectShiftCalendar(offset) => {
            if let Some(draft) = app.workbench_projects.new_project.as_mut().filter(|draft| {
                !draft.saving && matches!(
                    draft.editor, Some(WorkProjectProperty::StartDate | WorkProjectProperty::DueDate)
                )
            }) {
                draft.calendar_month = Some(task_board::shift_project_calendar_month(
                    draft.calendar_month, offset,
                ));
            }
        }
        Event::NewProjectCancel => {
            if app.workbench_projects.new_project.as_ref().is_some_and(|draft| !draft.saving) {
                app.workbench_projects.new_project = None;
            }
        }
        Event::NewProjectSubmit => return register_new_work_project(app),
        Event::NewProjectRegistered(generation, result) => {
            return finish_new_work_project(app, generation, result);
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
                AddDestination::TaskSettings => {
                    let previous = task_settings::project_path(app).map(str::to_owned);
                    if !app.workspace_state.recent_projects.contains(&path) {
                        app.workspace_state.recent_projects.push(path.clone());
                    }
                    update_recent_labels(app);
                    if task_settings::active_tab(app).is_some() && !task_settings::saving_catalog(app) {
                        app.task_settings_project = Some(path);
                        if app.workbench_projects.search(ProjectList::TaskSettings).is_some() {
                            app.workbench_projects.search = None;
                        }
                    }
                    return Task::batch([
                        refresh_lists(app),
                        task_settings::reload_if_project_changed(app, previous.as_deref()),
                    ]);
                }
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
                    let properties = if list.is_visible(app)
                        && app.task_board.work_project.as_ref().is_some_and(|project| !project.sidebar_open)
                    {
                        task_board::update(app, TaskBoardMessage::ToggleWorkProjectSidebar)
                    } else {
                        Task::none()
                    };
                    return Task::batch([open, properties, refresh_lists(app)]);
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
        Event::RefreshTaskSettings if ProjectList::TaskSettings.is_visible(app) => {
            let refresh = refresh_catalog(app, true);
            let settings = if let Some(tab) = task_settings::active_tab(app)
                && !task_settings::saving_catalog(app)
            {
                task_settings::load(app, tab)
            } else {
                Task::none()
            };
            return Task::batch([refresh, settings]);
        }
        Event::RefreshWorkspace if workspace_picker_open(app) => return refresh_catalog(app, true),
        event @ (Event::WorkspacePickerChanged(open) | Event::InlineProjectPickerChanged(open)) => {
            let inline = matches!(event, Event::InlineProjectPickerChanged(_));
            if !open {
                if workspace_picker_open_at(app, inline) {
                    close_workspace_picker(app);
                }
            } else {
                let endpoint = crate::app::config::gateway_client_endpoint();
                bind_endpoint(app, &endpoint);
                if let Some(path) = workspace_picker_target(app, inline).map(str::to_owned) {
                    close_workspace_picker(app);
                    app.navigation_mode.work_current_project_menu = None;
                    app.workspace_state.project_tools_menu_path = None;
                    app.workbench_projects.workspace_picker = Some(WorkspacePicker {
                        mode: app.navigation_mode.workspace_mode,
                        path,
                        inline,
                        window_id: active_window_id(app),
                    });
                    return Task::batch([
                        super::components::workbench_sidebar::reveal_workspace_project(),
                        ensure_project_catalog(app),
                        super::project_order::ensure_loaded(app, endpoint),
                    ]);
                }
            }
        }
        Event::WorkspaceProjectSelected(path) if app.workspace_state.recent_projects.contains(&path) => {
            let picker = active_workspace_picker(app)
                .or_else(|| app.navigation_mode.code_projects_menu_open.then_some(false));
            if let Some(inline) = picker {
                close_workspace_picker(app);
                if inline {
                    return super::git_workbench::select_inline_project(app, path);
                }
                if app.navigation_tabs.project_path.as_deref() != Some(path.as_str()) {
                    let linked = if app.has_linked_terminal_project() {
                        if let Some(rejection) = project_switch_rejection(app, &path) {
                            return rejection;
                        }
                        link_project(app, &path)
                    } else {
                        Task::none()
                    };
                    return Task::batch([
                        linked,
                        project::update(app, ProjectMessage::OpenRecentPressed(path)),
                    ]);
                }
            }
        }
        Event::ResizeTerminalSidebar(event) if event.ratio.is_finite() => {
            app
                .terminal_projects_layout
                .resize(event.split, event.ratio.clamp(0.07, 0.65));
        }
        Event::ResizeTaskSettingsSidebar(event) if ProjectList::TaskSettings.is_visible(app) => {
            app.task_settings_sidebar.resize(event);
        }
        Event::ToggleTaskSettingsSidebar if task_settings::active_tab(app).is_some() => {
            app.task_settings_sidebar.collapsed = !app.task_settings_sidebar.collapsed;
        }
        Event::CatalogLoaded(request, scope, show_error, result)
            if request == app.workbench_projects.catalog_request
                && scope == scope_key(&crate::app::config::gateway_client_endpoint()) =>
        {
            app.workbench_projects.catalog_loading = false;
            match result {
                Ok(projects) => {
                    let previous = task_settings::project_path(app).map(str::to_owned);
                    let first_load = app.workbench_projects.catalog.is_none();
                    apply_catalog(app, projects);
                    let settings = task_settings::reload_if_project_changed(app, previous.as_deref());
                    let inventory = crate::app::message::project_worktrees::catalog_changed(app);
                    let reopen = if first_load && app.startup_state == crate::app::state::NativeStartupState::Ready {
                        crate::app::message::terminal::workspace::reopen(app)
                    } else {
                        Task::none()
                    };
                    return Task::batch([inventory, reopen, settings]);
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
        Event::SwitcherExpanded(screen, expanded)
            if screen == app.navigation_tabs.screen
                && !app.main_windows.is_background_update()
                && app.work_browser.window_focused =>
        {
            app.workbench_projects.switcher_screen =
                active_window_id(app).filter(|_| expanded).map(|id| (id, screen));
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
    if list == ProjectList::TaskSettings && let Some(path) = &app.project_editor.project_edit_path {
        if path == &directory {
            app.workbench_projects.task_settings_editor_open = true;
        }
        return Task::none();
    }
    let list = if list.is_task_board() {
        app.task_board.work_toolbar_menu = None;
        ProjectList::Page(Screen::TaskBoard)
    } else if list == ProjectList::GitWorkbenchPicker {
        app.git_workbench.set_project_picker_open(false);
        close_list_controls(app, ProjectList::GitWorkbenchPicker);
        ProjectList::Page(Screen::GitWorkbench)
    } else if list == ProjectList::WorkspacePicker {
        close_workspace_picker(app);
        ProjectList::Page(Screen::Project)
    } else {
        list
    };
    app.workbench_projects.edit_request = app.workbench_projects.edit_request.wrapping_add(1);
    app.workbench_projects.editing = None;
    let Some(id) = id else {
        return open_editor(app, list, directory);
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
        move |result| Message::WorkbenchProjects(Box::new(Event::EditLoaded(request, result))),
    )
}

fn open_editor(app: &mut App, list: ProjectList, directory: String) -> Task<Message> {
    let task = project::update(app, ProjectMessage::ProjectEditOpened(directory));
    app.workbench_projects.task_settings_editor_open = list == ProjectList::TaskSettings;
    task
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
    if app.workbench_projects.adding || app.workbench_projects.new_project.is_some() {
        Task::none()
    } else {
        add(app, None, destination)
    }
}

pub(super) async fn select_project_folder() -> Result<Option<String>, String> {
    let Some(folder) = rfd::AsyncFileDialog::new().pick_folder().await else {
        return Ok(None);
    };
    folder.path().to_str().map(|path| Some(path.to_owned())).ok_or_else(|| "Invalid project path".into())
}

fn pick_new_work_project(app: &mut App) -> Task<Message> {
    if app.workbench_projects.adding || app.workbench_projects.new_project.is_some() {
        return Task::none();
    }
    let endpoint = crate::app::config::gateway_client_endpoint();
    if !crate::app::config::is_native_loopback_gateway(&endpoint) {
        return app.show_localized_toast(ToastKind::Error, "远程网关不支持选择本机目录。", vec![]);
    }
    app.workbench_projects.adding = true;
    let scope = scope_key(&endpoint);
    Task::perform(select_project_folder(), move |result| {
        Message::WorkbenchProjects(Box::new(Event::NewProjectFolderPicked { scope: scope.clone(), result }))
    })
}

fn open_new_work_project(
    app: &mut App,
    scope: String,
    result: Result<Option<String>, String>,
) -> Task<Message> {
    app.workbench_projects.adding = false;
    let endpoint = crate::app::config::gateway_client_endpoint();
    if scope != scope_key(&endpoint) || !ProjectList::Page(Screen::TaskBoard).is_visible(app) {
        return Task::none();
    }
    let directory = match result {
        Ok(Some(directory)) => directory,
        Ok(None) => return Task::none(),
        Err(_) => return app.show_localized_toast(ToastKind::Error, "添加项目失败", vec![]),
    };
    let state = &mut app.workbench_projects;
    state.new_project_generation = state.new_project_generation.wrapping_add(1);
    let generation = state.new_project_generation;
    state.new_project = Some(NewWorkProject {
        scope,
        generation,
        directory,
        properties: WorkProjectProperties::default(),
        calendar_month: None,
        member: None,
        fallback_member: endpoint.user_id().as_ref().to_owned(),
        editor: None,
        search: String::new(),
        saving: false,
        error: None,
    });
    app.task_board.work_toolbar_menu = None;
    Task::perform(task_board::project_lead_member(app, endpoint), move |member| {
        Message::WorkbenchProjects(Box::new(Event::NewProjectMemberLoaded(generation, member)))
    })
}

fn register_new_work_project(app: &mut App) -> Task<Message> {
    if !ProjectList::Page(Screen::TaskBoard).is_visible(app) {
        return Task::none();
    }
    let endpoint = crate::app::config::gateway_client_endpoint();
    let Some(draft) = app.workbench_projects.new_project.as_mut().filter(|draft| {
        !draft.saving && draft.scope == scope_key(&endpoint)
    }) else {
        return Task::none();
    };
    if !std::path::Path::new(&draft.directory).is_dir() {
        draft.error = Some("项目目录不存在或不可访问".into());
        return Task::none();
    }
    let default_properties = draft.properties == WorkProjectProperties::default();
    let request = RegisterWorkProjectRequest {
        directory: draft.directory.clone(),
        priority: draft.properties.priority,
        lead: draft.properties.lead.clone(),
        start_date: draft.properties.start_date,
        due_date: draft.properties.due_date,
    };
    draft.saving = true;
    draft.editor = None;
    draft.error = None;
    let generation = draft.generation;
    Task::perform(async move {
        let client = GatewayClient::new(endpoint)?;
        let tenant = client.endpoint().tenant_scope();
        if default_properties {
            return desktop_workspace::project_message::gateway::resolve_gateway_project(
                &client, tenant, &request.directory,
            ).await;
        }
        gateway_project::GatewayProjectClient::new(client.transport().clone())
            .project_register_work_project(tenant, &request).await.map(|response| response.project)
    }, move |result| Message::WorkbenchProjects(Box::new(Event::NewProjectRegistered(generation, result))))
}

fn finish_new_work_project(
    app: &mut App,
    generation: u64,
    result: Result<ProjectDto, String>,
) -> Task<Message> {
    let Some(draft) = app.workbench_projects.new_project.as_mut().filter(|draft| {
        draft.generation == generation && draft.saving
    }) else {
        return Task::none();
    };
    match result {
        Ok(project) => {
            let scope = draft.scope.clone();
            let picked = draft.directory.clone();
            app.workbench_projects.new_project = None;
            update(app, Event::Added {
                scope, from_picker: false, destination: AddDestination::TaskBoard,
                result: Ok(Some((project, picked))),
            })
        }
        Err(error) => {
            draft.saving = false;
            draft.error = Some(if error.starts_with("gateway request failed: 409 ") {
                "项目已登记，请在属性栏修改。".into()
            } else {
                error
            });
            Task::none()
        }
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
                    let Some(folder) = select_project_folder().await? else {
                        return Ok(None);
                    };
                    folder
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
        move |result| Message::WorkbenchProjects(Box::new(Event::Added { scope, from_picker, destination, result })),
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
    let previous = task_settings::project_path(app).map(str::to_owned);
    if hide_project(app, &path).is_err() {
        return app.show_localized_toast(ToastKind::Error, "移除项目失败", vec![]);
    }
    if app.task_settings_project.as_deref() == Some(path.as_str()) {
        app.task_settings_project = None;
    }
    app.workbench_projects.removing = None;
    let remove = project::update(app, ProjectMessage::RecentRemoveConfirmed(path));
    Task::batch([
        remove,
        refresh_lists(app),
        task_settings::reload_if_project_changed(app, previous.as_deref()),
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
    if app.workbench_projects.linked_directory.as_deref() == Some(path) {
        app.workbench_projects.linked_directory = None;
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
        move |result| Message::WorkbenchProjects(Box::new(Event::CatalogLoaded(request, scope, show_error, result))),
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

use std::collections::HashMap;

use desktop_workspace::project_order::{
    ProjectOrder,
    view::{DragEvent, DragView},
};
use iced::{Point, Subscription, Task};
use vw_gateway_client::{GatewayClient, GatewayEndpoint};

use super::config::{PreferencesScope, gateway_client_endpoint, preferences_scope};
use super::{App, Message, Screen};

const PREFERENCE: &str = "project_order";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectList {
    Page(Screen),
    #[cfg(not(target_arch = "wasm32"))]
    Terminal,
    #[cfg(not(target_arch = "wasm32"))]
    TaskBoardPicker,
    #[cfg(not(target_arch = "wasm32"))]
    TaskSettings,
    #[cfg(not(target_arch = "wasm32"))]
    WorkspacePicker,
    #[cfg(not(target_arch = "wasm32"))]
    GitWorkbenchPicker,
}

impl ProjectList {
    pub(crate) fn is_task_board(self) -> bool {
        match self {
            Self::Page(Screen::TaskBoard) => true,
            #[cfg(not(target_arch = "wasm32"))]
            Self::TaskBoardPicker => true,
            _ => false,
        }
    }

    pub(crate) fn is_visible(self, app: &App) -> bool {
        match self {
            Self::Page(screen) => {
                let visible = match screen {
                    Screen::TaskBoard => app.task_board_active(),
                    #[cfg(not(target_arch = "wasm32"))]
                    Screen::GitWorkbench => super::resource_tabs::apps::active_git(app).is_some(),
                    #[cfg(not(target_arch = "wasm32"))]
                    Screen::CliWorkbench => super::resource_tabs::apps::workbench_visible(app),
                    _ => false,
                };
                (visible || screen == app.navigation_tabs.screen)
                    && !app.navigation_panels.show_system_settings
                    && !app.terminal.is_fullscreen
            }
            #[cfg(not(target_arch = "wasm32"))]
            Self::Terminal => super::cli_workbench::terminal_panel_visible(app),
            #[cfg(not(target_arch = "wasm32"))]
            Self::TaskBoardPicker => {
                Self::Page(Screen::TaskBoard).is_visible(app)
                    && app.task_board.work_toolbar_menu
                        == Some(desktop_task_board::work_views::WorkToolbarMenu::Projects)
            }
            #[cfg(not(target_arch = "wasm32"))]
            Self::TaskSettings => {
                super::components::system_settings::task_settings::active_tab(app).is_some()
                    && !app.task_settings_sidebar.collapsed
            }
            #[cfg(not(target_arch = "wasm32"))]
            Self::WorkspacePicker => super::workbench_projects::workspace_picker_open(app),
            #[cfg(not(target_arch = "wasm32"))]
            Self::GitWorkbenchPicker => {
                Self::Page(Screen::GitWorkbench).is_visible(app)
                    && app.git_workbench.project_picker_open()
            }
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Loaded(u64, Result<ProjectOrder, String>),
    OpenManagementMenu(String, Point),
    TogglePin(String),
    SortByName(ProjectList),
    Drag(ProjectList, DragEvent),
    FinishDrag(DragEvent),
}

struct Drag {
    list: ProjectList,
    source: String,
    target: Option<String>,
}

#[derive(Default)]
pub(crate) struct State {
    scope: Option<PreferencesScope>,
    orders: HashMap<PreferencesScope, ProjectOrder>,
    loading: bool,
    request: u64,
    drag: Option<Drag>,
    pub(crate) management_menu_anchor: Option<Point>,
}

impl State {
    pub(crate) fn order(&self) -> Option<&ProjectOrder> {
        self.orders.get(self.scope.as_ref()?)
    }

    pub(crate) fn sort<T>(&self, projects: &mut [T], path: impl Fn(&T) -> &str) {
        if let Some(order) = self.order() {
            order.sort(projects, path);
        }
    }

    pub(crate) fn drag(&self, list: ProjectList) -> Option<DragView<'_>> {
        let drag = self.drag.as_ref().filter(|drag| drag.list == list)?;
        Some(DragView { source: &drag.source, target: drag.target.as_deref() })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn cancel_drag(&mut self, list: ProjectList) {
        if self.drag(list).is_some() {
            self.drag = None;
        }
    }
}

pub(crate) fn ensure_loaded(app: &mut App, endpoint: GatewayEndpoint) -> Task<Message> {
    let scope = preferences_scope(&endpoint);
    let state = &mut app.project_order;
    if state.scope.as_ref() != Some(&scope) {
        state.scope = Some(scope);
        app.session_ui_projection.sidebar.get_mut().take();
        state.loading = false;
        state.request = state.request.wrapping_add(1);
        state.drag = None;
        if state.management_menu_anchor.take().is_some() {
            app.workspace_state.project_tools_menu_path = None;
        }
    }
    if state.loading || state.order().is_some() {
        return Task::none();
    }
    state.loading = true;
    state.request = state.request.wrapping_add(1);
    let request = state.request;
    Task::perform(
        async move {
            let client = GatewayClient::new(endpoint)?;
            let preferences = gateway_desktop_settings::GatewayDesktopSettingsClient::new(
                client.transport().clone(),
            )
            .desktop_preferences_get()
            .await?;
            match preferences.get(PREFERENCE) {
                Some(value) => {
                    serde_json::from_value(value.clone()).map_err(|error| error.to_string())
                }
                None => Ok(ProjectOrder::default()),
            }
        },
        move |result| Message::ProjectOrdering(Box::new(Event::Loaded(request, result))),
    )
}

pub(crate) fn subscription(app: &App) -> Subscription<Message> {
    if app.project_order.drag.is_none() {
        return Subscription::none();
    }
    desktop_workspace::project_order::view::subscription(app.main_window_id)
        .map(|event| Message::ProjectOrdering(Box::new(Event::FinishDrag(event))))
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    match event {
        Event::Loaded(request, result)
            if app.project_order.loading && request == app.project_order.request =>
        {
            let state = &mut app.project_order;
            let scope = preferences_scope(&gateway_client_endpoint());
            if state.scope.as_ref() == Some(&scope) {
                state.loading = false;
                match result {
                    Ok(order) => {
                        state.orders.insert(scope, order);
                        app.session_ui_projection.sidebar.get_mut().take();
                        #[cfg(not(target_arch = "wasm32"))]
                        if super::workbench_projects::workspace_picker_open(app)
                            && app.workbench_projects.search(ProjectList::WorkspacePicker).is_none()
                        {
                            return super::components::workbench_sidebar::reveal_workspace_project();
                        }
                    }
                    Err(_) => tracing::debug!("failed to load project order preferences"),
                }
            }
        }
        Event::OpenManagementMenu(path, point)
            if management_visible(app) && app.workspace_state.recent_projects.contains(&path) =>
        {
            app.project_order.drag = None;
            app.workspace_state.project_tools_menu_path = Some(path);
            app.project_order.management_menu_anchor = Some(point);
        }
        Event::TogglePin(path) if management_visible(app) => {
            app.workspace_state.project_tools_menu_path = None;
            app.project_order.management_menu_anchor = None;
            return toggle_pin(app, ProjectList::Page(Screen::Projects), &path);
        }
        Event::SortByName(list) => return sort_by_name(app, list),
        Event::Drag(list, event) => return drag(app, list, event),
        Event::FinishDrag(event) => {
            if let Some(list) = app.project_order.drag.as_ref().map(|drag| drag.list) {
                return drag(app, list, event);
            }
        }
        _ => {}
    }
    Task::none()
}

pub(super) fn toggle_pin(app: &mut App, list: ProjectList, path: &str) -> Task<Message> {
    if !project_paths(app, list, false).contains(&path) {
        return Task::none();
    }
    let was_pinned = app.project_order.order().is_some_and(|order| order.is_pinned(path));
    let pin_task = edit(app, |order| order.toggle_pin(path));
    if !was_pinned && app.navigation_sidebar.custom_sections.assign_project(path, None) {
        let save_section = app.save_desktop_preference(
            crate::app::state::SIDEBAR_CUSTOM_SECTIONS_PREF_KEY,
            app.navigation_sidebar.custom_sections.to_json(),
        );
        return Task::batch([pin_task, save_section]);
    }
    pin_task
}

pub(crate) fn unpin_if_pinned(app: &mut App, path: &str) -> Task<Message> {
    if !app.project_order.order().is_some_and(|order| order.is_pinned(path)) {
        return Task::none();
    }
    edit(app, |order| {
        if order.is_pinned(path) {
            order.toggle_pin(path);
        }
    })
}

fn sort_by_name(app: &mut App, list: ProjectList) -> Task<Message> {
    if !list_editable(app, list) {
        return Task::none();
    }
    let Some(mut order) = app.project_order.order().cloned() else {
        return Task::none();
    };
    let projects = project_entries(app, list, false);
    if projects.is_empty() {
        return Task::none();
    }
    order.sort_by_name(&projects);
    app.project_order.drag = None;
    edit(app, |current| *current = order)
}

fn edit(app: &mut App, update: impl FnOnce(&mut ProjectOrder)) -> Task<Message> {
    let endpoint = gateway_client_endpoint();
    let scope = preferences_scope(&endpoint);
    let state = &mut app.project_order;
    if state.scope.as_ref() != Some(&scope) {
        return ensure_loaded(app, endpoint);
    }
    let Some(order) = state.orders.get_mut(&scope) else { return Task::none() };
    update(order);
    app.session_ui_projection.sidebar.get_mut().take();
    let value = serde_json::json!(order);
    app.save_desktop_preference(PREFERENCE, value)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn neighbors<'a>(
    app: &'a App,
    list: ProjectList,
    path: &str,
) -> (Option<&'a str>, Option<&'a str>) {
    let Some(order) = app.project_order.order() else { return (None, None) };
    order.neighbors(&project_paths(app, list, true), path)
}

pub(super) fn move_to(app: &mut App, list: ProjectList, source: &str, target: &str) -> Task<Message> {
    let Some(mut order) = app.project_order.order().cloned() else { return Task::none() };
    let visible = project_paths(app, list, true);
    let mut projects = project_paths(app, list, false);
    projects.extend(app.workspace_state.recent_projects.iter().map(String::as_str));
    if !order.move_to(&projects, &visible, source, target) {
        return Task::none();
    }
    edit(app, |current| *current = order)
}

fn drag(app: &mut App, list: ProjectList, event: DragEvent) -> Task<Message> {
    if !list_editable(app, list) {
        app.project_order.drag = None;
        return Task::none();
    }
    let state = &mut app.project_order;
    match event {
        DragEvent::Start(source) if state.order().is_some() => {
            state.drag = Some(Drag { list, source, target: None });
        }
        DragEvent::Hover(path) => {
            if let Some(drag) = state.drag.as_mut().filter(|drag| drag.list == list) {
                drag.target = Some(path);
            }
        }
        DragEvent::Leave(path) => {
            if let Some(drag) = &mut state.drag
                && drag.list == list
                && drag.target.as_ref() == Some(&path)
            {
                drag.target = None;
            }
        }
        DragEvent::Drop => {
            if let Some(Drag { list: origin, source, target: Some(target) }) = state.drag.take()
                && origin == list
            {
                return move_to(app, list, &source, &target);
            }
        }
        DragEvent::Cancel => state.drag = None,
        _ => {}
    }
    Task::none()
}

fn list_editable(app: &App, list: ProjectList) -> bool {
    list.is_visible(app) && (list != ProjectList::Page(Screen::Projects) || management_visible(app))
}

fn management_visible(app: &App) -> bool {
    app.navigation_tabs.screen == Screen::Projects
        && !app.navigation_panels.show_system_settings
        && app.worktree_settings.active_tab == super::state::ProjectManagementTab::Projects
}

fn project_paths(app: &App, list: ProjectList, filtered: bool) -> Vec<&str> {
    ordered_projects(app, list, filtered).into_iter().map(|(path, _)| path).collect()
}

pub(super) fn ordered_projects(app: &App, list: ProjectList, filtered: bool) -> Vec<(&str, &str)> {
    let mut projects = project_entries(app, list, filtered);
    app.project_order.sort(&mut projects, |(path, _)| path);
    projects
}

fn project_entries(app: &App, list: ProjectList, filtered: bool) -> Vec<(&str, &str)> {
    let uses_recent_projects = match list {
        ProjectList::Page(Screen::Home | Screen::Projects) => true,
        #[cfg(not(target_arch = "wasm32"))]
        ProjectList::WorkspacePicker => true,
        _ => list.is_task_board(),
    };
    if !uses_recent_projects {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let query = if filtered {
                super::components::workbench_sidebar::project_query(app, list)
            } else {
                String::new()
            };
            return workbench_entries(app, list, &query);
        }
        #[cfg(target_arch = "wasm32")]
        return Vec::new();
    }
    let workspace = &app.workspace_state;
    let query = match (list, filtered) {
        (ProjectList::Page(Screen::Projects), true) => {
            workspace.recent_project_query.trim().to_lowercase()
        }
        #[cfg(not(target_arch = "wasm32"))]
        (list, true) if list.is_task_board() || list == ProjectList::WorkspacePicker => {
            super::components::workbench_sidebar::project_query(app, list)
        }
        _ => String::new(),
    };
    use desktop_settings_workspace::system_settings_projects::matching_projects;
    #[cfg(not(target_arch = "wasm32"))]
    if list == ProjectList::WorkspacePicker && !query.is_empty() && !query.contains(['/', '\\']) {
        // A shared parent such as the user's home directory can match every project.
        return matching_projects(&workspace.recent_projects, &workspace.recent_projects_edits, "")
            .filter(|(_, path, name)| {
                let folder = path.rsplit(['/', '\\']).find(|part| !part.is_empty()).unwrap_or_default();
                super::components::workbench_sidebar::matches_project(&query, name, folder)
            })
            .map(|(_, path, name)| (path, name))
            .collect();
    }
    matching_projects(
        &workspace.recent_projects,
        &workspace.recent_projects_edits,
        &query,
    )
    .map(|(_, path, name)| (path, name))
    .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn workbench_entries<'a>(app: &'a App, list: ProjectList, query: &str) -> Vec<(&'a str, &'a str)> {
    use super::components::workbench_sidebar::matches_project;
    let mut paths: Vec<_> = match list {
        ProjectList::Terminal => app
            .workbench_projects
            .catalog()
            .into_iter()
            .flat_map(|catalog| catalog.values())
            .map(|project| (project.directory.as_str(), project.name.as_str()))
            .collect(),
        ProjectList::Page(Screen::CliWorkbench) => app.cli_workbench.project_names().collect(),
        ProjectList::Page(Screen::GitWorkbench) | ProjectList::GitWorkbenchPicker => {
            app.git_workbench.project_names().collect()
        }
        ProjectList::TaskSettings => {
            use super::components::system_settings::task_settings;

            let mut seen = std::collections::HashSet::new();
            task_settings::projects(app)
                .filter(|path| seen.insert(*path))
                .map(|path| (path, task_settings::project_name(app, path)))
                .collect()
        }
        _ => Vec::new(),
    };
    paths.retain(|(path, name)| matches_project(query, name, path));
    paths
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "project_order_tests.rs"]
mod tests;

use super::{App, Kind, Message, Screen, ViewMessage, active, apps, find, panel_tabs, tabs};
use iced::Task;

pub(crate) mod runtime;

pub(crate) fn active_id(app: &App) -> Option<u64> {
    let id = active(app)?;
    let tab = find(app, id)?;
    (matches!(tab.kind, Kind::App(apps::Page::TaskBoard))
        && tab.project == app.navigation_tabs.project_path)
        .then_some(id)
}

pub(crate) fn selected_behind_settings(app: &App) -> bool {
    if app.navigation_tabs.screen != Screen::Project {
        return false;
    }
    if super::active_promoted(app).is_some() {
        return active_id(app).is_some();
    }
    let mode = app.navigation_mode.workspace_mode;
    let selected = super::work_resources::selected_mode(app, mode);
    matches!(selected, super::WorkResourceMode::Dynamic(id)
        if super::work_resources::tab_visible(app, selected)
            && find(app, id).is_some_and(|tab| matches!(tab.kind, Kind::App(apps::Page::TaskBoard))))
}

pub(crate) fn open_panel(app: &mut App) -> Task<Message> {
    let existing = panel_tabs(app)
        .find(|tab| matches!(tab.kind, Kind::App(apps::Page::TaskBoard)))
        .map(|tab| tab.id);
    let id = existing.unwrap_or_else(|| super::insert(app, Kind::App(apps::Page::TaskBoard)));
    let select = super::select_panel(app, id);
    Task::batch([select, apps::activate(app)])
}

// Switching the task project leaves the workspace chat and files in place.
pub(crate) fn switch_project(app: &mut App, path: &str) -> Option<Task<Message>> {
    let id = active_id(app)?;
    if app.board_project().as_deref() == Some(path) {
        return Some(Task::none());
    }
    Some(runtime::change_project(app, id, path))
}

pub(crate) fn close(app: &mut App, id: u64) -> Task<Message> {
    if super::panel_owns(app, id) {
        super::remove(app, id)
    } else {
        tabs::close_pane(app, tabs::work_resource_tab_id(id))
    }
}

pub(crate) fn owner(app: &App, id: u64, project: &str) -> Option<String> {
    let tab = find(app, id)?;
    if !matches!(tab.kind, Kind::App(apps::Page::TaskBoard)) {
        return None;
    }
    let key = if tab.promoted {
        tabs::work_resource_tab_id(id)
    } else {
        desktop_workspace::projects::project_tab(tab.project.as_deref()?).0
    };
    (app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == key)
        && (app.resource_tabs.boards.matches_project(id, project)
            || std::path::Path::new(project).is_dir()))
    .then_some(key)
}

pub(crate) fn restore(app: &mut App, id: u64, project: &str) -> Task<Message> {
    if active_id(app) == Some(id) {
        return switch_project(app, project).unwrap_or_else(Task::none);
    }
    let Some(key) = owner(app, id, project) else { return Task::none() };
    let select = if app.navigation_tabs.active_tab_id.as_ref() != Some(&key) {
        tabs::update(app, ViewMessage::TabSelected(key))
    } else {
        Task::none()
    };
    let panel =
        if super::panel_owns(app, id) { super::select_panel(app, id) } else { Task::none() };
    let activate = apps::activate(app);
    let change = switch_project(app, project).unwrap_or_else(Task::none);
    Task::batch([select, panel, activate, change])
}

// Inactive split panes cannot share the selected board's editors or overlays.
pub(crate) fn preview(app: &App, id: Option<u64>) -> iced::Element<'_, Message> {
    use iced::Length;
    use iced::widget::{column, container, text};

    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let (project, board) = if let Some(id) = id {
        let project =
            find(app, id).and_then(|tab| tab.board_project.as_ref().or(tab.project.as_ref()));
        (project, app.resource_tabs.boards.parked(id))
    } else {
        let project = app
            .navigation_tabs
            .open_tabs
            .iter()
            .find(|tab| tab.screen == Screen::TaskBoard)
            .and_then(|tab| tab.project_path.as_ref());
        (project, Some(app.resource_tabs.boards.workspace(&app.task_board)))
    };
    if let Some(board) = board.filter(|board| {
        board.work_prefs_project.as_ref() == project
            || (board.work_prefs_project.is_none()
                && id
                    .zip(project)
                    .is_some_and(|(id, path)| app.resource_tabs.boards.matches_project(id, path)))
    }) {
        return crate::app::views::task_board::parked_display(
            app,
            board,
            project.map_or("", String::as_str),
        );
    }
    let mut rows = column![text(i18n.__("任务池")).size(18)].spacing(12);
    if let Some(path) = project {
        rows = rows.push(text(path.as_str()).size(13));
    }
    container(rows).padding(20).width(Length::Fill).height(Length::Fill).clip(true).into()
}

use crate::app::{App, Message, Screen, project_order};
use crate::app::message::{SettingsMessage, ProjectMessage};
use crate::app::views::home::{project_avatar, parse_hex_color};
use desktop_chat_input::input_panel::quick_messages::WorkspaceProjectStyle;
use desktop_settings_workspace::system_settings_projects::{self as domain, Event, ViewState};
use desktop_settings_workspace::{messages::WorktreeSettingsMessage as WorktreeEvent, project_worktrees};
use desktop_ui_controls::system_settings_common::{
    icon_svg, settings_field_label, settings_muted_text_style,
    select::settings_project_select,
};
use iced::widget::{column, container, row, text};
use iced::{Alignment, Element, Length};
use crate::app::{i18n::I18n, state::ProjectManagementTab};
fn message(event: Event) -> Message {
    match event {
        Event::RecentProjectDeleteRequested(idx) => Message::Settings(Box::new(SettingsMessage::RecentProjectDeleteRequested(idx))),
        Event::RecentProjectDeleteCanceled => Message::Settings(Box::new(SettingsMessage::RecentProjectDeleteCanceled)),
        Event::RecentProjectDeleteConfirmed(idx) => Message::Settings(Box::new(SettingsMessage::RecentProjectDeleteConfirmed(idx))),
        Event::RecentProjectQueryChanged(query) => Message::Settings(Box::new(SettingsMessage::RecentProjectQueryChanged(query))),
        Event::OpenRecentPressed(path) => Message::Project(Box::new(ProjectMessage::OpenRecentPressed(path))),
        Event::ProjectToolsMenuToggled(path) => Message::Project(Box::new(ProjectMessage::ProjectToolsMenuToggled(path))),
        Event::ProjectEditOpened(path) => Message::Project(Box::new(ProjectMessage::ProjectEditOpened(path))),
        Event::ProjectCopyPathPressed(path) => {
            Message::Project(Box::new(ProjectMessage::ProjectCopyPathPressed(path)))
        }
        Event::OpenProjectDirectory(path) => {
            Message::Project(Box::new(ProjectMessage::RecentRevealPressed(path)))
        }
        Event::ProjectToolsMenuClosed => Message::Project(Box::new(ProjectMessage::ProjectToolsMenuClosed)),
        Event::OpenFolderPressed => Message::Project(Box::new(ProjectMessage::OpenFolderPressed)),
        Event::OpenProjectContextMenu(path, point) => {
            Message::ProjectOrdering(Box::new(project_order::Event::OpenManagementMenu(path, point)))
        }
        Event::ToggleProjectPin(path) => Message::ProjectOrdering(Box::new(project_order::Event::TogglePin(path))),
        Event::SortProjectsByName => Message::ProjectOrdering(Box::new(project_order::Event::SortByName(
            project_order::ProjectList::Page(Screen::Projects),
        ))),
        Event::DragProject(event) => Message::ProjectOrdering(Box::new(project_order::Event::Drag(project_order::ProjectList::Page(Screen::Projects), event))),
    }
}
fn avatar<'a, M: Clone + 'static>(
    name: &str,
    path: &str,
    icon: Option<&str>,
    color: Option<&str>,
    size: f32,
) -> Element<'a, M> {
    project_avatar(name, path, icon, color.and_then(parse_hex_color), size)
}

pub(crate) fn workspace_project_style<M: Clone + 'static>(
    app: &App,
) -> WorkspaceProjectStyle<'_, M> {
    #[cfg(not(target_arch = "wasm32"))]
    let workbench_order = {
        let projects = project_order::ordered_projects(
            app,
            project_order::ProjectList::Page(Screen::CliWorkbench),
            false,
        );
        if projects.is_empty() {
            let mut catalog: Vec<_> = app
                .workbench_projects
                .catalog()
                .into_iter()
                .flat_map(|catalog| catalog.values())
                .collect();
            catalog.sort_unstable_by(|left, right| left.id.cmp(&right.id));
            catalog.into_iter().map(|project| project.directory.as_str()).collect()
        } else {
            projects.into_iter().map(|(path, _)| path).collect()
        }
    };
    WorkspaceProjectStyle {
        order: app.project_order.order(),
        #[cfg(not(target_arch = "wasm32"))]
        workbench_order,
        #[cfg(target_arch = "wasm32")]
        workbench_order: Vec::new(),
        metadata: &app.workspace_state.recent_projects_meta,
        avatar,
    }
}

fn appearance<'a>(app: &'a App, path: &str) -> (Option<&'a str>, Option<&'a str>) {
    app.workspace_state
        .recent_projects_meta
        .iter()
        .find(|meta| meta.path == path)
        .map_or((None, None), |meta| (meta.icon.as_deref(), meta.icon_color.as_deref()))
}

pub(crate) fn project_avatar_for_path<'a, M: Clone + 'static>(
    app: &App,
    name: &str,
    path: &str,
    size: f32,
) -> Element<'a, M> {
    let (icon, color) = appearance(app, path);
    avatar(name, path, icon, color, size)
}

fn state(app: &App) -> ViewState<'_> {
    ViewState {
        project_path: &app.navigation_tabs.project_path,
        project_tools_menu_path: &app.workspace_state.project_tools_menu_path, recent_projects: &app.workspace_state.recent_projects,
        recent_projects_edits: &app.workspace_state.recent_projects_edits, recent_project_delete_confirm_idx: app.workspace_state.recent_project_delete_confirm_idx,
        recent_project_query: &app.workspace_state.recent_project_query, desktop_locale: app.general_settings.desktop_locale,
        order: app.project_order.order(),
        drag: app.project_order.drag(project_order::ProjectList::Page(Screen::Projects)),
        project_menu_anchor: app.project_order.management_menu_anchor,
    }
}
pub(crate) fn project_paths(app: &App) -> Vec<String> {
    let mut paths = Vec::new();
    for path in app.navigation_tabs.project_path.iter().chain(&app.workspace_state.recent_projects) {
        if !paths.contains(path) {
            paths.push(path.clone());
        }
    }
    paths
}

fn worktree_project_picker(app: &App, i18n: I18n) -> Element<'_, Message> {
    let state = &app.worktree_settings;
    let paths = project_paths(app);
    if paths.is_empty() {
        return text(i18n.__("暂无可用项目")).style(settings_muted_text_style).into();
    }
    let picker = settings_project_select(
        paths,
        state.selected_project.clone(),
        |path| app.workspace_state.recent_projects_meta.iter()
            .find(|meta| meta.path == path && !meta.name.is_empty())
            .map(|meta| meta.name.as_str()),
        |path| Message::ProjectWorktrees(Box::new(WorktreeEvent::ProjectSelected(path))),
    )
    .placeholder(i18n.__("选择项目"))
    .width(Length::Fill)
    .disabled(state.managed.git_deleting || state.cleanup.pending.is_some());
    row![
        icon_svg(desktop_assets::assets::Icon::FolderClosed, 16.0),
        settings_field_label(i18n.__("当前项目")),
        container(picker).width(Length::Fill).max_width(320),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}

pub(crate) fn page(app: &App) -> Element<'_, Message> {
    let state = &app.worktree_settings;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let endpoint = crate::app::gateway_client_endpoint();
    let local = crate::app::config::is_native_loopback_gateway(&endpoint);
    let content = match state.active_tab {
        ProjectManagementTab::Projects => view(app),
        ProjectManagementTab::Worktrees => {
            let picker = worktree_project_picker(app, i18n);
            if state.selected_project.is_some() {
                column![
                    picker,
                    project_worktrees::inventory(state, i18n, local).map(|msg| Message::ProjectWorktrees(Box::new(msg))),
                ]
                .spacing(16)
                .into()
            } else {
                picker
            }
        }
        ProjectManagementTab::Configuration => {
            project_worktrees::configuration(state, i18n).map(|msg| Message::ProjectWorktrees(Box::new(msg)))
        }
    };
    let tabs = desktop_settings_shell::centered_content(
        project_worktrees::tabs(state, i18n).map(|msg| Message::ProjectWorktrees(Box::new(msg))),
    );
    let content = desktop_settings_shell::content_page(column![content], false, false);
    let content = iced::widget::keyed::Column::with_children([(state.active_tab, content)])
        .height(Length::Fill);
    let base = column![tabs, content]
    .padding(iced::Padding::ZERO.top(24))
    .spacing(16)
    .height(Length::Fill)
    .into();
    project_worktrees::overlays(i18n, state, base, |msg| Message::ProjectWorktrees(Box::new(msg)))
}

fn view(app: &App) -> Element<'_, Message> {
    domain::view(&state(app), message, avatar, &|path| appearance(app, path))
}
#[cfg(test)]
#[path = "system_settings_projects_ui_refresh_30_tests.rs"]
mod system_settings_projects_ui_refresh_30_tests;

#[cfg(test)]
#[path = "project_worktree_tests.rs"]
mod project_worktree_tests;

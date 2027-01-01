use crate::app::components::system_settings_common::{
    rounded_action_btn_style, settings_error_banner, settings_page_heading,
};
use crate::app::i18n::I18n;
use crate::app::views::workflow_manager::{self, WorkflowManagerMessage};
use crate::app::{App, Message};
use desktop_settings_shell::SystemTab;
use desktop_workflow_ui::workflow_manager::WORKFLOW_PAGE_PADDING;
use iced::widget::{button, column, container, text};
use iced::{Element, Length, Task};

pub(in crate::app) mod catalog;
pub(in crate::app) mod labels;
pub(in crate::app) mod releases;
pub(in crate::app) mod modules;
pub(in crate::app) mod properties;

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) mod quick_actions;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) mod sidebar;

fn workspace_project(app: &App) -> Option<&str> {
    app.project_editor.project_edit_path.as_deref().or(app.navigation_tabs.project_path.as_deref())
}

pub(in crate::app) fn projects(app: &App) -> impl Iterator<Item = &str> {
    let editor_path = app.project_editor.project_edit_path.as_deref();
    #[cfg(not(target_arch = "wasm32"))]
    let preferred_editor = editor_path.filter(|_| !app.workbench_projects.task_settings_editor_open);
    #[cfg(target_arch = "wasm32")]
    let preferred_editor = editor_path;
    preferred_editor
        .into_iter()
        .chain(app.navigation_tabs.project_path.as_deref())
        .chain(app.workspace_state.recent_projects.iter().map(String::as_str))
        .chain(editor_path)
        .filter(move |path| {
            #[cfg(not(target_arch = "wasm32"))]
            if app.workbench_projects.active_removed().is_some_and(|removed| removed.contains(*path)) {
                return false;
            }
            !path.trim().is_empty()
        })
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn project_name<'a>(app: &'a App, path: &'a str) -> &'a str {
    if desktop_workspace::projects::is_builtin_workspace_project(path) {
        return desktop_workspace::projects::BUILTIN_WORKSPACE_PROJECT_NAME;
    }
    app.workspace_state.recent_projects_meta.iter()
        .find(|project| project.path == path && !project.name.trim().is_empty())
        .map(|project| project.name.as_str())
        .unwrap_or_else(|| path.rsplit(['/', '\\']).find(|part| !part.is_empty()).unwrap_or(path))
}

pub(in crate::app) fn active_tab(app: &App) -> Option<SystemTab> {
    let tab = app.navigation_panels.system_settings_tab;
    (app.navigation_panels.show_system_settings && contains_tab(tab)).then_some(tab)
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn on_board(app: &App) -> bool {
    active_tab(app).is_some()
        && (app.navigation_tabs.screen == crate::app::Screen::TaskBoard
            || crate::app::resource_tabs::board::selected_behind_settings(app))
}

pub(super) fn contains_tab(tab: SystemTab) -> bool {
    SystemTab::TASK_TABS.contains(&tab)
}

pub(in crate::app) fn project_path(app: &App) -> Option<&str> {
    if active_tab(app).is_some() {
        app.task_settings_project
            .as_deref()
            .filter(|selected| projects(app).any(|path| path == *selected))
            .or_else(|| app.resource_tabs.boards.mounted().and_then(|_| app.board_project().as_deref()))
            .or_else(|| projects(app).next())
    } else if app.task_board.task_board_create_modal_open
        && matches!(app.task_board.create.editor,
            Some(desktop_task_board::creation::Field::PropertyDefinition
                | desktop_task_board::creation::Field::ReleaseDefinition(_)))
    {
        app.task_board.create.project_path.as_deref()
    } else if matches!(
        app.task_board.detail.editor,
        Some(desktop_task_board::detail::Field::ReleaseDefinition(_)
            | desktop_task_board::detail::Field::LabelDefinition
            | desktop_task_board::detail::Field::ModuleDefinition)
    ) && app.board_project().as_deref() == Some(app.task_board.detail.project.as_str())
    {
        app.board_project().as_deref()
    } else {
        workspace_project(app)
    }
}

pub(in crate::app) fn select_project(app: &mut App, path: String) -> Task<Message> {
    let Some(tab) = active_tab(app) else {
        return Task::none();
    };
    if saving_catalog(app) || !projects(app).any(|project| project == path) {
        return Task::none();
    }
    let changed = project_path(app) != Some(path.as_str());
    app.task_settings_project = Some(path);
    if changed { load(app, tab) } else { Task::none() }
}

pub(in crate::app) fn reload_if_project_changed(app: &mut App, previous: Option<&str>) -> Task<Message> {
    match active_tab(app) {
        Some(tab) if project_path(app) != previous => load(app, tab),
        _ => Task::none(),
    }
}

pub(in crate::app) fn saving_catalog(app: &App) -> bool {
    let saving = app.task_release_settings.saving() || app.task_label_settings.saving() || app.task_module_settings.saving()
        || app.task_property_settings.saving();
    #[cfg(not(target_arch = "wasm32"))]
    let saving = saving || app.task_quick_actions.settings.saving();
    saving
}

#[cfg(target_arch = "wasm32")]
fn project_picker(app: &App, tab: SystemTab) -> Element<'_, Message> {
    use crate::app::components::system_settings_common::settings_field_label;
    use desktop_assets::assets::Icon;
    use desktop_ui_controls::system_settings_common::select::settings_project_select;
    use desktop_ui_controls::tooltip::project_tooltip;
    use iced::Alignment;
    use iced::widget::{row, tooltip};

    let i18n = I18n::new(app.general_settings.desktop_locale);
    let mut paths = Vec::new();
    for path in projects(app) {
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    let display_name = |path: &str| {
        app.workspace_state
            .recent_projects_meta
            .iter()
            .find(|project| project.path == path && !project.name.is_empty())
            .map(|project| project.name.as_str())
    };
    let options = paths.iter().map(|path| (*path).to_owned()).collect::<Vec<_>>();
    let selected = project_path(app);
    let picker = settings_project_select(
        options,
        selected.map(str::to_owned),
        display_name,
        Message::TaskSettingsProjectSelected,
    )
    .placeholder(i18n.__("暂无可用项目"))
    .width(Length::Fill)
    .disabled(saving_catalog(app));
    let picker = if let (SystemTab::TaskWorkflow, Some(path)) = (tab, selected) {
        let name = path.rsplit(['/', '\\']).find(|part| !part.is_empty()).unwrap_or(path);
        project_tooltip(picker.trigger_label(name), name, path, tooltip::Position::Right)
    } else {
        picker.into()
    };
    row![
        catalog::glyph(Icon::FolderClosed, 16.0),
        settings_field_label(i18n.__("当前项目")),
        container(picker).width(Length::Fill).max_width(320),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}

pub(in crate::app) fn load(app: &mut App, tab: SystemTab) -> Task<Message> {
    if !contains_tab(tab) {
        return Task::none();
    }
    #[cfg(not(target_arch = "wasm32"))]
    let projects = Task::batch([
        crate::app::workbench_projects::ensure_project_catalog(app),
        crate::app::project_order::ensure_loaded(app, crate::app::config::gateway_client_endpoint()),
    ]);
    let content = match tab {
        SystemTab::TaskWorkflow => {
            app.workflow_manager.dismiss_dialogs();
            workflow_manager::update_app(app, WorkflowManagerMessage::RefreshLifecycles)
        }
        SystemTab::TaskLabels => labels::update(app, labels::Event::Refresh),
        SystemTab::TaskReleases => releases::update(app, releases::Event::Open),
        SystemTab::TaskModules => modules::update(app, modules::Event::Refresh),
        SystemTab::TaskProperties => properties::update(app, properties::Event::Refresh),
        #[cfg(not(target_arch = "wasm32"))]
        SystemTab::TaskQuickActions => quick_actions::load(app),
        _ => Task::none(),
    };
    #[cfg(not(target_arch = "wasm32"))]
    return Task::batch([projects, content]);
    #[cfg(target_arch = "wasm32")]
    content
}

pub(super) fn shell<'a>(
    app: &'a App,
    active_tab: SystemTab,
    width: f32,
    mobile: bool,
    mut help: Option<Element<'static, Message>>,
) -> Element<'a, Message> {
    use crate::app::components::system_settings_common::{
        settings_close_button, settings_tab_button, settings_tab_row,
    };
    use crate::app::message;
    use desktop_ui_controls::system_settings_common::tabs::settings_tab_button_with_trailing;
    use iced::Alignment;
    use iced::widget::row;

    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let tabs = settings_tab_row(SystemTab::TASK_TABS.map(|tab| {
        let label = i18n.__(tab.label());
        let select = Message::Settings(Box::new(message::SettingsMessage::SystemTabSelected(tab)));
        if tab == active_tab && let Some(help) = help.take() {
            return settings_tab_button_with_trailing(label, help, true, select).into();
        }
        settings_tab_button(label, tab == active_tab, Some(select)).into()
    }));
    let close = if mobile {
        message::ViewMessage::MobileBack
    } else {
        message::ViewMessage::ToggleSystemSettings
    };
    let actions = row![].spacing(6).align_y(Alignment::Center);
    #[cfg(not(target_arch = "wasm32"))]
    let actions = actions.extend(sidebar::header_control(app));
    let actions = actions.push(settings_close_button(Message::View(Box::new(close))));
    let tabs = container(tabs.wrap().vertical_spacing(4)).width(Length::Fill);
    let header: Element<'_, Message> = if width < 550.0 {
        column![container(actions).align_right(Length::Fill), tabs].spacing(4).into()
    } else {
        row![tabs, actions].spacing(8).align_y(Alignment::Center).into()
    };
    column![
        container(header).padding([8, 12]),
        view(app, active_tab),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

pub(super) fn view(app: &App, tab: SystemTab) -> Element<'_, Message> {
    #[cfg(not(target_arch = "wasm32"))]
    return sidebar::view(app, tab);
    #[cfg(target_arch = "wasm32")]
    page(app, tab)
}

fn page(app: &App, tab: SystemTab) -> Element<'_, Message> {
    let workflow = tab == SystemTab::TaskWorkflow;
    let page = column![].width(Length::Fill);
    #[cfg(target_arch = "wasm32")]
    let page = page
        .push(container(project_picker(app, tab)).padding([8, WORKFLOW_PAGE_PADDING[1]]))
        .spacing(8);

    let content = content(app, tab);
    let content = if workflow {
        content
    } else {
        container(content).padding(WORKFLOW_PAGE_PADDING).width(Length::Fill).into()
    };
    desktop_settings_shell::content_page(
        page.push(content),
        true,
        workflow || super::active_tab_help_modal_open(app, tab),
    )
}

fn content(app: &App, tab: SystemTab) -> Element<'_, Message> {
    match tab {
        SystemTab::TaskWorkflow => workflow(app),
        SystemTab::TaskLabels => labels::view(app),
        SystemTab::TaskReleases => releases::view(app),
        SystemTab::TaskModules => modules::view(app),
        SystemTab::TaskProperties => properties::view(app),
        #[cfg(not(target_arch = "wasm32"))]
        SystemTab::TaskQuickActions => quick_actions::view(app),
        #[cfg(target_arch = "wasm32")]
        SystemTab::TaskQuickActions => {
            let i18n = I18n::new(app.general_settings.desktop_locale);
            settings_page_heading(
                i18n.__(tab.label()),
                i18n.__("请在桌面客户端管理项目目录中的快捷操作。"),
            )
            .into()
        }
        _ => unreachable!("task settings tab"),
    }
}

fn workflow(app: &App) -> Element<'_, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let title = i18n.__(SystemTab::TaskWorkflow.label());
    let state = &app.workflow_manager;
    let content = if let Some(error) = state.lifecycles_error() {
        let retry = button(text(i18n.__("重试")).size(13))
            .padding([8, 12])
            .style(rounded_action_btn_style)
            .on_press(Message::WorkflowManager(Box::new(WorkflowManagerMessage::RefreshLifecycles)));
        column![
            settings_page_heading(title, i18n.__("工作流加载失败")),
            settings_error_banner(i18n.__(error)),
            retry,
        ]
        .spacing(12)
        .width(Length::Fill)
        .into()
    } else if !state.lifecycles_loaded() {
        settings_page_heading(title, i18n.__("正在加载工作流…"))
    } else {
        return workflow_manager::settings_content(app);
    };
    container(content).padding(WORKFLOW_PAGE_PADDING).width(Length::Fill).into()
}

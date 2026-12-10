use super::detail::{activity, activity_author, activity_author_avatar, property_rows};
use super::style::{PANEL_INSET, SCROLL_INSET, muted_icon, navigation_button, quiet_action};
use crate::app::components::system_settings_common::{
    icon_svg, rounded_action_btn_style, settings_divider, settings_muted_text_style,
    settings_panel_style,
};
use crate::app::i18n::I18n;
use crate::app::message::{ProjectMessage, TaskBoardMessage, ViewMessage};
use crate::app::project_order::{ProjectList, ordered_projects};
use crate::app::{App, Message, Screen};
use desktop_assets::assets::Icon;
use desktop_task_board::board::{task_status_marker, task_title, task_title_color};
use desktop_task_board::task_type;
use desktop_task_board::work_views::{
    BuiltinWorkView, WORK_PROJECT_ACTIVITY_PREVIEW_SIZE, WorkProjectTab, WorkScopeField, WorkToolbarMenu,
};
use desktop_task_model::{Task, TaskStatus};
use desktop_ui_controls::{
    overlays::BelowOverlay, single_line_label::SingleLineLabel,
    system_settings_common::settings_divider_style, tooltip::tooltip_dark_style,
};
use iced::widget::{
    Column, Row, Space, button, column, container, responsive, row, rule, scrollable, stack, text,
    tooltip,
};
use iced::{Alignment, Color, Element, Font, Length, Padding};
use std::collections::HashMap;
use vw_api_agent_scheduler::{
    AgentSchedulerProjectActivityEntry, AgentSchedulerProjectActivityKind as ActivityKind,
};

pub(in crate::app) mod access;
mod breakdown;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) mod create;
mod progress;
mod properties;
mod sidebar;

const CONTENT_WIDTH: f32 = 760.0;
const PROJECT_SIDEBAR_WIDTH: f32 = 320.0;
const SEMIBOLD: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };
pub(super) const PROJECT_LIST: ProjectList = ProjectList::Page(Screen::TaskBoard);

pub(super) fn selected_project_path(app: &App) -> Option<&str> {
    let board = &app.task_board;
    let path = app.navigation_tabs.project_path.as_deref()?;
    if board.work_project.is_some() {
        return Some(path);
    }
    board.selected_work_view.as_ref()?;
    let selection = board.work_filter.scopes.get(&WorkScopeField::Project)?;
    if selection.excluded || selection.values.len() != 1 {
        return None;
    }
    let id = selection.values.first()?;
    if board.work_snapshot_project_id.as_ref() == Some(id) {
        return Some(path);
    }
    board.work_project_snapshots.iter()
        .find(|project| &project.project_id == id)
        .map(|project| project.directory.as_str())
}

pub(super) fn snapshot_name(
    app: &App,
    project: &desktop_task_board::state::WorkProjectSnapshot,
) -> String {
    project.name.clone().filter(|name| !name.trim().is_empty()).unwrap_or_else(|| {
        desktop_workspace::basic::display_name_for_path(
            &app.workspace_state.recent_projects_meta,
            &project.directory,
        )
    })
}

pub(super) fn view<'a>(
    app: &'a App,
    path: &'a str,
    selected: WorkProjectTab,
    show_sidebar: bool,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let name = desktop_workspace::basic::display_name_for_path(
        &app.workspace_state.recent_projects_meta,
        path,
    );
    let header_name = name.clone();
    let header = responsive(move |size| {
        let navigation = project_navigation(
            app, i18n, path, &header_name, selected, size.width < 550.0,
        );
        let mut actions = project_actions(app, i18n, path, selected);
        if !show_sidebar {
            actions = actions.push(super::work_sidebar::work_buttons(app, i18n));
        }
        let actions = container(actions)
            .height(super::style::HEADER_HEIGHT)
            .align_y(Alignment::Center);
        if size.width >= 430.0 {
            row![container(navigation).width(Length::Fill), actions].spacing(8).into()
        } else {
            column![container(actions).align_right(Length::Fill), navigation].into()
        }
    })
    .height(Length::Shrink);
    let header = container(header)
        .padding([0.0, PANEL_INSET])
        .width(Length::Fill)
        .style(super::style::sidebar_surface);
    let body = project_body(app, i18n, path, name, selected);
    column![header, settings_divider(), body].width(Length::Fill).height(Length::Fill).into()
}

fn project_navigation<'a>(
    app: &'a App,
    i18n: I18n,
    path: &str,
    name: &str,
    selected: WorkProjectTab,
    narrow: bool,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let count = board.task_board_tasks.iter().filter(|task| !task.deleted && !task.archived).count();
    let saved = board.saved_work_views.iter().find(|view| {
        selected == WorkProjectTab::Tasks && board.selected_work_view.as_ref() == Some(&view.id)
    });
    let name_editing = saved.is_some() && board.work_view_name_editing;
    let title = if name_editing {
        super::work_display::view_name_editor(app, i18n, Length::Fixed(142.0))
    } else {
        picker(app, Some((path, name)))
    };
    let tabs = [
        (WorkProjectTab::Overview, "概览"),
        (WorkProjectTab::Tasks, "任务"),
        (WorkProjectTab::Activity, "活动"),
    ];
    let tabs = row(tabs.into_iter().map(|(tab, label)| {
        let count = (tab == WorkProjectTab::Tasks && (!board.task_board_loading || count > 0))
            .then_some(count);
        project_tab(i18n, tab, label, count, tab == selected)
    }))
    .spacing(5)
    .align_y(Alignment::Center)
    .wrap();
    let mut header = row![title, tabs].spacing(5).align_y(Alignment::Center);
    if let Some(view) = saved.filter(|_| !name_editing) {
        header = header.push(super::work_display::saved_view_title(app, i18n, view, true));
    }
    if selected == WorkProjectTab::Tasks {
        super::work_filter_bar::with_controls(app, i18n, header, saved, None, narrow)
    } else {
        header.wrap().vertical_spacing(5).into()
    }
}

fn project_actions<'a>(
    app: &'a App,
    i18n: I18n,
    path: &str,
    selected: WorkProjectTab,
) -> Row<'a, Message> {
    let tasks = selected == WorkProjectTab::Tasks;
    let actions = if tasks {
        let open = app.task_board.work_toolbar_menu == Some(WorkToolbarMenu::Display);
        let trigger = project_action(
            super::work_display::mode_icon(app.task_board.work_display_mode()),
            open,
            TaskBoardMessage::ShowWorkToolbarMenu((!open).then_some(WorkToolbarMenu::Display)),
        );
        let display: Element<'a, Message> = if open {
            BelowOverlay::new(trigger, super::work_display::display_options(app, i18n))
                .show(true)
                .align_right(true)
                .within_window()
                .gap(5.0)
                .dismiss_on_escape()
                .on_close(TaskBoardMessage::ShowWorkToolbarMenu(None).into())
                .into()
        } else {
            project_action_hint(trigger, i18n.__("显示设置"), None)
        };
        row![display].spacing(6).align_y(Alignment::Center)
    } else {
        row![]
    };
    let create = project_action(
        Icon::PencilSquare,
        false,
        TaskBoardMessage::CreateTaskInProject(path.to_owned()),
    );
    let sidebar_open = app
        .task_board
        .work_project
        .as_ref()
        .is_some_and(|project| project.sidebar_open);
    let sidebar = project_action(
        Icon::LayoutSidebarReverse,
        sidebar_open,
        TaskBoardMessage::ToggleWorkProjectSidebar,
    );
    actions
        .spacing(5)
        .align_y(Alignment::Center)
        .push(project_action_hint(create, i18n.__("新建任务"), tasks.then_some("C")))
        .push(container(Space::new()).width(1).height(16).style(settings_divider_style))
        .push(project_action_hint(
            sidebar,
            i18n.__(if sidebar_open { "隐藏属性栏" } else { "显示属性栏" }),
            None,
        ))
}

fn project_action<'a>(
    icon: Icon,
    active: bool,
    message: TaskBoardMessage,
) -> button::Button<'a, Message> {
    let glyph = icon_svg(icon, 16.0).style(move |theme, status| {
        if active {
            iced::widget::svg::Style { color: Some(theme.palette().text) }
        } else {
            muted_icon(theme, status)
        }
    });
    button(container(glyph).center(30))
        .padding(0)
        .style(move |theme, status| super::style::toolbar_icon_button(theme, status, active))
        .on_press(message.into())
}

fn project_action_hint<'a>(
    action: button::Button<'a, Message>,
    label: &'a str,
    shortcut: Option<&'static str>,
) -> Element<'a, Message> {
    let mut hint = row![text(label).size(12)].spacing(7).align_y(Alignment::Center);
    if let Some(shortcut) = shortcut {
        hint = hint.push(container(text(shortcut).size(11)).padding([1, 5]).style(|_| {
            container::Style {
                background: Some(Color::WHITE.scale_alpha(0.10).into()),
                border: iced::Border {
                    color: Color::WHITE.scale_alpha(0.16),
                    width: 1.0,
                    radius: 5.0.into(),
                },
                ..Default::default()
            }
        }));
    }
    tooltip(action, hint, tooltip::Position::Bottom)
        .gap(6)
        .padding(7)
        .style(tooltip_dark_style)
        .into()
}

fn project_body<'a>(
    app: &'a App,
    i18n: I18n,
    path: &'a str,
    name: String,
    selected: WorkProjectTab,
) -> Element<'a, Message> {
    use desktop_ui_controls::system_settings_common::panels::settings_right_drawer_overlay;

    let sidebar_open = app
        .task_board
        .work_project
        .as_ref()
        .is_some_and(|project| project.sidebar_open);
    responsive(move |size| {
        let content = match selected {
            WorkProjectTab::Overview => page(overview(app, i18n, path, name.clone())),
            WorkProjectTab::Tasks => super::work_display::project_tasks(app),
            WorkProjectTab::Activity => page(timeline(app, i18n, path)),
        };
        let mut body = row![container(content).width(Length::Fill).height(Length::Fill)]
            .width(Length::Fill)
            .height(Length::Fill);
        let drawer = if sidebar_open {
            if size.width >= 720.0 {
                body = body
                    .push(
                        container(Space::new())
                            .width(1)
                            .height(Length::Fill)
                            .style(settings_divider_style),
                    )
                    .push(sidebar::view(app, i18n, path, PROJECT_SIDEBAR_WIDTH, false));
                None
            } else {
                let sidebar =
                    sidebar::view(app, i18n, path, size.width.min(PROJECT_SIDEBAR_WIDTH), true);
                Some((TaskBoardMessage::ToggleWorkProjectSidebar.into(), sidebar))
            }
        } else {
            None
        };
        settings_right_drawer_overlay(body.into(), drawer)
    })
    .into()
}

fn project_tab(
    i18n: I18n,
    tab: WorkProjectTab,
    label: &'static str,
    count: Option<usize>,
    selected: bool,
) -> Element<'static, Message> {
    let mut label = row![text(i18n.__(label)).size(13).font(if selected {
        SEMIBOLD
    } else {
        Font::DEFAULT
    })]
    .spacing(5)
    .align_y(Alignment::Center);
    if let Some(count) = count {
        label = label.push(text(count.to_string()).size(12).style(settings_muted_text_style));
    }
    let action = button(container(label).center_y(Length::Fill))
        .height(super::style::HEADER_HEIGHT)
        .padding([0, 10])
        .style(move |theme, status| {
            let mut style = quiet_action(theme, status);
            if !selected && status == button::Status::Active {
                style.text_color = theme.palette().text.scale_alpha(0.72);
            }
            style
        })
        .on_press(TaskBoardMessage::SelectWorkProjectTab(tab).into());
    if selected {
        let indicator = rule::horizontal(2).style(|theme: &iced::Theme| rule::Style {
            color: theme.palette().text,
            ..rule::default(theme)
        });
        stack![action, container(indicator).align_bottom(Length::Fill).padding([0, 4])].into()
    } else {
        action.into()
    }
}

pub(super) fn picker<'a>(app: &'a App, current: Option<(&str, &str)>) -> Element<'a, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let open = app.task_board.work_toolbar_menu == Some(WorkToolbarMenu::Projects);
    let label = match current {
        Some((path, name)) => row![
            property_rows::project_marker(app, Some(path), name),
            container(SingleLineLabel::new(name.to_owned(), 14.0).font(SEMIBOLD).shrink())
                .max_width(168),
        ],
        None => row![
            icon_svg(Icon::FolderClosed, 16.0).style(muted_icon),
            text(i18n.__("项目")).size(13)
        ],
    };
    let close = TaskBoardMessage::ShowWorkToolbarMenu(None);
    let label = label
        .push(icon_svg(Icon::ChevronDown, 12.0).style(muted_icon))
        .spacing(7)
        .align_y(Alignment::Center);
    let anchor = button(container(label).center_y(Length::Fill))
        .height(32)
        .padding([5, 8])
        .style(move |theme, status| navigation_button(theme, status, open))
        .on_press(
            TaskBoardMessage::ShowWorkToolbarMenu((!open).then_some(WorkToolbarMenu::Projects))
                .into(),
        );
    if !open {
        return anchor.into();
    }

    let mut items = column![].spacing(3).width(Length::Fill);
    if current.is_some() {
        items = items
            .push(super::work_filter_picker::menu_row(
                Icon::ClipboardCheck,
                i18n.__("全部任务").to_owned(),
                TaskBoardMessage::SelectWorkView(BuiltinWorkView::AllTasks),
                false,
            ))
            .push(settings_divider());
    }
    let current = current.map(|(path, _)| path);
    #[cfg(not(target_arch = "wasm32"))]
    let menu = {
        let list = ProjectList::TaskBoardPicker;
        let (header, projects) = managed_list(app, list, current);
        let menu = picker_panel(Some(header), items.push(projects));
        crate::app::components::workbench_sidebar::with_project_menu(app, list, menu)
    };
    #[cfg(target_arch = "wasm32")]
    let menu = picker_panel(None, items.push(navigation_rows(app, current, true)));

    let overlay = BelowOverlay::new(anchor, menu)
        .show(true)
        .within_window()
        .gap(6.0)
        .on_close(close.into());
    #[cfg(not(target_arch = "wasm32"))]
    if app.workbench_projects.search(ProjectList::TaskBoardPicker).is_some() {
        return overlay.into();
    }
    overlay.dismiss_on_escape().into()
}

fn picker_panel<'a>(
    header: Option<Element<'a, Message>>,
    rows: Column<'a, Message>,
) -> Element<'a, Message> {
    let scroll = scrollable(container(rows).width(Length::Fill).padding([0.0, SCROLL_INSET]))
        .height(Length::Shrink)
        .direction(scrollable::Direction::Vertical(scrollbar()));
    container(column(header.into_iter()).push(scroll))
        .width(246)
        .max_height(320)
        .padding([6, 2])
        .style(settings_panel_style)
        .into()
}

#[cfg(target_arch = "wasm32")]
pub(super) fn navigation_rows(
    app: &App,
    current: Option<&str>,
    in_picker: bool,
) -> Column<'static, Message> {
    let mut rows = column![].spacing(3).width(Length::Fill);
    for (path, name) in ordered_projects(app, PROJECT_LIST, false) {
        let selected = current == Some(path);
        let label = row![
            property_rows::project_marker(app, Some(path), name),
            SingleLineLabel::new(name.to_owned(), 13.0),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let action = project_selection(path, in_picker, selected);
        let link = button(label)
            .padding(if in_picker { [6, 8] } else { [5, 6] })
            .width(Length::Fill)
            .height(32)
            .style(move |theme, status| navigation_button(theme, status, selected && in_picker))
            .on_press(action);
        rows = rows.push(if in_picker {
            link.into()
        } else {
            super::work_sidebar::project_group(app, path, name, selected, link.into())
        });
    }
    rows
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn managed_list<'a>(
    app: &'a App,
    list: ProjectList,
    current: Option<&str>,
) -> (Element<'a, Message>, Column<'a, Message>) {
    use crate::app::components::workbench_sidebar::{
        project_avatar_row, project_header, project_query, sidebar_note,
    };
    use crate::app::workbench_projects::Event;
    use iced::widget::tooltip::Position;

    let refresh = (!app.workbench_projects.catalog_loading)
        .then_some(Message::WorkbenchProjects(Event::RefreshTaskBoard));
    let header = project_header(app, list, refresh);
    let projects = ordered_projects(app, list, true);
    let mut rows = column![].spacing(3).width(Length::Fill);
    if projects.is_empty() {
        let i18n = I18n::new(app.general_settings.desktop_locale);
        let label = if app.workbench_projects.catalog_loading {
            "加载中"
        } else if !project_query(app, list).is_empty() {
            "未找到匹配的项目"
        } else {
            "暂无项目"
        };
        rows = rows.push(container(sidebar_note(i18n.__(label))).padding([3, 7]));
    }
    let catalog = app.workbench_projects.catalog();
    let in_picker = list == ProjectList::TaskBoardPicker;
    let tooltip = if in_picker { Position::Bottom } else { Position::Right };
    for (path, name) in projects {
        let id = catalog.and_then(|catalog| catalog.get(path)).map(|project| project.id.as_str());
        let selected = current == Some(path);
        let link = project_avatar_row(
            app,
            list,
            name.to_owned(),
            path,
            id,
            selected && in_picker,
            Some(project_selection(path, in_picker, selected)),
            tooltip,
        );
        rows = rows.push(if in_picker {
            link
        } else {
            super::work_sidebar::project_group(app, path, name, selected, link)
        });
    }
    (header, rows)
}

fn project_selection(path: &str, in_picker: bool, selected: bool) -> Message {
    match (in_picker, selected) {
        (true, true) => TaskBoardMessage::ShowWorkToolbarMenu(None),
        (true, false) => TaskBoardMessage::OpenWorkProject(path.to_owned()),
        (false, _) => TaskBoardMessage::OpenWorkProjectTasks(path.to_owned()),
    }
    .into()
}

fn page(content: Element<'_, Message>) -> Element<'_, Message> {
    let content = container(content).width(Length::Fill).max_width(CONTENT_WIDTH);
    scrollable(
        container(content).center_x(Length::Fill).padding(Padding::from([24.0, 24.0]).bottom(32.0)),
    )
    .direction(scrollable::Direction::Vertical(scrollbar()))
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn scrollbar() -> scrollable::Scrollbar {
    scrollable::Scrollbar::new().width(4).scroller_width(4)
}

fn overview<'a>(app: &'a App, i18n: I18n, path: &'a str, name: String) -> Element<'a, Message> {
    let avatar = crate::app::components::system_settings_projects::project_avatar_for_path(
        app, &name, path, 44.0,
    );
    let title =
        row![avatar, text(name).size(26).font(SEMIBOLD).wrapping(text::Wrapping::WordOrGlyph)]
            .spacing(12)
            .align_y(Alignment::Center);
    column![
        column![title, project_settings(i18n, path)].spacing(12),
        column![
            text(i18n.__("资源")).size(16).font(SEMIBOLD),
            project_resources(app, i18n, path)
        ]
        .spacing(10),
    ]
    .spacing(26)
    .width(Length::Fill)
    .into()
}

fn project_settings(i18n: I18n, path: &str) -> Element<'static, Message> {
    button(
        row![icon_svg(Icon::Gear, 15.0).style(muted_icon), text(i18n.__("项目配置")).size(13),]
            .spacing(7)
            .align_y(Alignment::Center),
    )
    .padding([7, 10])
    .style(rounded_action_btn_style)
    .on_press(Message::Project(ProjectMessage::ProjectEditOpened(path.to_owned())))
    .into()
}

fn project_resources<'a>(app: &App, i18n: I18n, path: &'a str) -> Element<'a, Message> {
    let folder = container(
        column![
            row![
                icon_svg(Icon::FolderClosed, 16.0).style(muted_icon),
                text(i18n.__("项目文件夹")).size(14).font(SEMIBOLD)
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(path)
                .size(13)
                .style(settings_muted_text_style)
                .wrapping(text::Wrapping::WordOrGlyph),
            button(text(i18n.__("打开文件夹")).size(13))
                .padding([7, 10])
                .style(rounded_action_btn_style)
                .on_press(Message::View(ViewMessage::OpenPathInFinder(path.to_owned()))),
        ]
        .spacing(8),
    )
    .width(Length::Fill)
    .padding(14);
    let mut resources = column![folder].width(Length::Fill);
    if app.workspace_state.project_is_git_repo {
        let mut repository = column![
            row![
                icon_svg(Icon::GitBranch, 16.0).style(muted_icon),
                text(i18n.__("仓库")).size(14).font(SEMIBOLD),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        ]
        .spacing(8);
        if let Some(branch) = &app.git.selected_branch {
            repository = repository.push(
                row![
                    text(i18n.__("当前分支")).size(13).style(settings_muted_text_style),
                    SingleLineLabel::new(branch.clone(), 13.0),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        resources = resources.push(settings_divider()).push(container(repository).padding(14));
    }
    container(resources).style(settings_panel_style).into()
}

fn timeline<'a>(app: &'a App, i18n: I18n, path: &str) -> Element<'a, Message> {
    column![
        text(i18n.__("活动")).size(19).font(SEMIBOLD),
        text(i18n.__("项目内任务的创建与状态变更。"))
            .size(13)
            .style(settings_muted_text_style)
            .wrapping(text::Wrapping::WordOrGlyph),
        activity_list(app, i18n, path, false),
    ]
    .spacing(8)
    .width(Length::Fill)
    .into()
}

fn activity_list<'a>(app: &'a App, i18n: I18n, path: &str, compact: bool) -> Column<'a, Message> {
    let board = &app.task_board;
    let mut content = column![].spacing(if compact { 4 } else { 8 }).width(Length::Fill);
    let Some(state) = board.work_project.as_ref().map(|project| &project.activity) else {
        return content;
    };
    if state.entries.is_empty() {
        let label = if state.pending.is_some() {
            "加载中"
        } else if state.retry_append.is_some() {
            "加载失败"
        } else {
            "暂无项目活动"
        };
        content = content.push(
            container(text(i18n.__(label)).size(13).style(settings_muted_text_style))
                .padding([if compact { 4 } else { 15 }, 0]),
        );
    }
    let tasks: HashMap<_, _> = board
        .task_board_tasks
        .iter()
        .filter(|task| !task.deleted)
        .map(|task| (task.id.as_str(), task))
        .collect();
    let workflow = board.task_board_settings.workflow();
    let limit = if compact { WORK_PROJECT_ACTIVITY_PREVIEW_SIZE } else { state.entries.len() };
    for entry in state.entries.iter().take(limit) {
        let task = tasks.get(entry.cursor.task_id.as_ref()).copied();
        let (marker, description, status) = match &entry.activity {
            ActivityKind::StatusChanged { from_status_key, to_status_key } => {
                let (Some(from), Some(to)) =
                    (TaskStatus::parse_key(from_status_key), TaskStatus::parse_key(to_status_key))
                else {
                    continue;
                };
                if from == to {
                    continue;
                }
                let label =
                    |status| property_rows::workflow_status_label(i18n, status, workflow.as_ref());
                let change = i18n
                    .format("状态从 %s 改为 %s", &[label(from).into(), label(to).into()])
                    .expect("valid status change message");
                (property_rows::mark(Icon::Journals), change, Some(to))
            }
            ActivityKind::Created { author } => {
                match author.as_deref().filter(|author| !author.trim().is_empty()) {
                    Some(author) => (
                        activity_author_avatar(app, i18n, author),
                        i18n.format("%s 创建了任务", &[activity_author(app, i18n, author).into()])
                            .expect("valid task creation message"),
                        task.map(|task| task.status),
                    ),
                    None => (
                        property_rows::mark(Icon::Clock),
                        i18n.__("任务创建").to_owned(),
                        task.map(|task| task.status),
                    ),
                }
            }
        };
        content = content.push(activity_row(
            i18n,
            path,
            entry,
            task,
            marker,
            description,
            status,
            compact,
        ));
    }
    if !compact {
        let action = match (state.pending, state.retry_append, state.next_cursor.is_some()) {
            (Some(_), _, _) if !state.entries.is_empty() => Some(("加载中", None)),
            (None, Some(append), _) => Some(("重试", Some(append))),
            (None, None, true) => Some(("加载更多", Some(true))),
            _ => None,
        };
        if let Some((label, append)) = action {
            let button = button(text(i18n.__(label)).size(13))
                .padding([6, 10])
                .style(quiet_action)
                .on_press_maybe(
                    append
                        .map(|append| TaskBoardMessage::LoadWorkProjectActivity { append }.into()),
                );
            content = content.push(container(button).center_x(Length::Fill).padding([5, 0]));
        }
    }
    content
}

fn activity_row<'a>(
    i18n: I18n,
    path: &str,
    entry: &'a AgentSchedulerProjectActivityEntry,
    task: Option<&Task>,
    marker: Element<'static, Message>,
    description: String,
    status: Option<TaskStatus>,
    compact: bool,
) -> Element<'a, Message> {
    let task_id = entry.cursor.task_id.as_ref();
    let title = task.map_or_else(|| entry.task_title.clone(), task_title);
    let mut link_content = row![].spacing(6).align_y(Alignment::Center);
    if let Some(task) = task {
        link_content = link_content.push(task_type::marker(i18n, task.task_type));
    }
    if let Some(status) = status {
        link_content = link_content.push(task_status_marker(status));
    }
    let task_link = button(
        link_content
            .push(
                container(SingleLineLabel::new(task_id.to_owned(), 12.0).shrink())
                    .max_width(104)
                    .style(|theme| iced::widget::container::Style {
                        text_color: settings_muted_text_style(theme).color,
                        ..Default::default()
                    }),
            )
            .push(SingleLineLabel::new(title, 12.0).color_maybe(task.and_then(task_title_color))),
    )
    .width(Length::Fill)
    .padding([4, 5])
    .style(quiet_action)
    .on_press(
        TaskBoardMessage::OpenTaskDetail {
            project_path: path.to_owned(),
            task_id: task_id.to_owned(),
        }
        .into(),
    );
    let description =
        text(description).size(if compact { 12 } else { 14 }).wrapping(text::Wrapping::WordOrGlyph);
    let timestamp = u64::try_from(entry.cursor.timestamp_ms.0).unwrap_or_default();
    let time = text(activity::time_label(i18n, timestamp))
        .size(if compact { 11 } else { 12 })
        .style(settings_muted_text_style);
    let marker = container(marker).center_x(22);
    let entry = if compact {
        row![
            marker.padding(Padding::ZERO.top(2)),
            column![description, row![task_link, time].spacing(4).align_y(Alignment::Center),]
                .spacing(2)
                .width(Length::Fill),
        ]
    } else {
        row![marker, column![description, task_link].spacing(2).width(Length::Fill), time]
            .align_y(Alignment::Center)
    };
    entry.spacing(8).padding([if compact { 3 } else { 6 }, 0]).width(Length::Fill).into()
}

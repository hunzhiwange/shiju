use super::detail::{activity, display_author, property_rows};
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
use desktop_task_board::board::{task_status_marker, task_title};
use desktop_task_board::work_views::{BuiltinWorkView, WorkProjectTab, WorkToolbarMenu};
use desktop_task_model::{Task, TaskStatus};
use desktop_ui_controls::{overlays::BelowOverlay, single_line_label::SingleLineLabel};
use iced::widget::{Column, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Font, Length, Padding};
use std::cmp::Reverse;

const CONTENT_WIDTH: f32 = 760.0;
const SEMIBOLD: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };
pub(super) const PROJECT_LIST: ProjectList = ProjectList::Page(Screen::TaskBoard);

pub(super) fn view<'a>(
    app: &'a App,
    path: &'a str,
    selected: WorkProjectTab,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let name = desktop_workspace::basic::display_name_for_path(
        &app.workspace_state.recent_projects_meta,
        path,
    );
    let count = app
        .task_board
        .task_board_tasks
        .iter()
        .filter(|task| !task.deleted && !task.archived)
        .count();
    let tabs = [
        (WorkProjectTab::Overview, "概览"),
        (WorkProjectTab::Tasks, "任务"),
        (WorkProjectTab::Activity, "活动"),
    ];
    let mut header = row![picker(app, Some((path, &name)))].spacing(5).align_y(Alignment::Center);
    for (tab, label) in tabs {
        let mut label = row![text(i18n.__(label)).size(13)].spacing(5).align_y(Alignment::Center);
        if tab == WorkProjectTab::Tasks && (!app.task_board.task_board_loading || count > 0) {
            label = label.push(text(count.to_string()).size(12).style(settings_muted_text_style));
        }
        header = header.push(
            button(label)
                .height(32)
                .padding([6, 10])
                .style(move |theme, status| navigation_button(theme, status, tab == selected))
                .on_press(TaskBoardMessage::SelectWorkProjectTab(tab).into()),
        );
    }
    let header = container(header.wrap().vertical_spacing(5))
        .padding([8.0, PANEL_INSET])
        .width(Length::Fill)
        .style(super::style::sidebar_surface);
    let body = match selected {
        WorkProjectTab::Overview => page(overview(app, i18n, path, name)),
        WorkProjectTab::Tasks => super::work_display::project_tasks(app),
        WorkProjectTab::Activity => page(timeline(app, i18n, path)),
    };
    column![header, settings_divider(), body].width(Length::Fill).height(Length::Fill).into()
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
    let anchor = button(
        label
            .push(icon_svg(Icon::ChevronDown, 12.0).style(muted_icon))
            .spacing(7)
            .align_y(Alignment::Center),
    )
    .height(32)
    .padding([5, 8])
    .style(move |theme, status| navigation_button(theme, status, open))
    .on_press(
        TaskBoardMessage::ShowWorkToolbarMenu((!open).then_some(WorkToolbarMenu::Projects)).into(),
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
        let action = project_selection(path, selected && in_picker);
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
            Some(project_selection(path, selected && in_picker)),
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

fn project_selection(path: &str, close_picker: bool) -> Message {
    if close_picker {
        TaskBoardMessage::ShowWorkToolbarMenu(None).into()
    } else {
        TaskBoardMessage::OpenWorkProject(path.to_owned()).into()
    }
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
    let settings = button(
        row![icon_svg(Icon::Gear, 15.0).style(muted_icon), text(i18n.__("项目配置")).size(13),]
            .spacing(7)
            .align_y(Alignment::Center),
    )
    .padding([7, 10])
    .style(rounded_action_btn_style)
    .on_press(Message::Project(ProjectMessage::ProjectEditOpened(path.to_owned())));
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
    column![
        column![title, settings].spacing(12),
        column![
            text(i18n.__("资源")).size(16).font(SEMIBOLD),
            container(resources).style(settings_panel_style)
        ]
        .spacing(10),
    ]
    .spacing(26)
    .width(Length::Fill)
    .into()
}

fn timeline<'a>(app: &'a App, i18n: I18n, path: &str) -> Element<'a, Message> {
    let board = &app.task_board;
    let workflow = board.task_board_settings.workflow();
    let mut entries = Vec::new();
    for task in board.task_board_tasks.iter().filter(|task| !task.deleted) {
        if task.created_at_ms > 0 {
            entries.push((task.created_at_ms, task, None));
        }
        entries.extend(
            task.logs.iter().filter_map(|log| {
                Some((log.timestamp_ms, task, Some(activity::status_change(log)?)))
            }),
        );
    }
    entries.sort_by_key(|(timestamp, _, _)| Reverse(*timestamp));

    let mut content = column![
        text(i18n.__("活动")).size(19).font(SEMIBOLD),
        text(i18n.__("项目内任务的创建与状态变更。"))
            .size(13)
            .style(settings_muted_text_style)
            .wrapping(text::Wrapping::WordOrGlyph),
    ]
    .spacing(8)
    .width(Length::Fill);
    if entries.is_empty() {
        let label =
            if board.task_board_loading { "正在加载任务…" } else { "暂无项目活动" };
        content = content.push(
            container(text(i18n.__(label)).size(13).style(settings_muted_text_style))
                .padding([15, 0]),
        );
    }
    for (timestamp, task, transition) in entries {
        let (marker, description, status) = match transition {
            Some((from, to)) => {
                let label =
                    |status| property_rows::workflow_status_label(i18n, status, workflow.as_ref());
                let change = i18n
                    .format("状态从 %s 改为 %s", &[label(from).into(), label(to).into()])
                    .expect("valid status change message");
                (property_rows::mark(Icon::Journals), change, to)
            }
            None => match task.created_by.as_deref().filter(|author| !author.trim().is_empty()) {
                Some(author) => (
                    property_rows::assignee_avatar(app, i18n, author),
                    i18n.format("%s 创建了任务", &[display_author(i18n, author).into()])
                        .expect("valid task creation message"),
                    task.status,
                ),
                None => {
                    (property_rows::mark(Icon::Clock), i18n.__("任务创建").to_owned(), task.status)
                }
            },
        };
        content =
            content.push(activity_row(i18n, path, timestamp, task, marker, description, status));
    }
    content.into()
}

fn activity_row<'a>(
    i18n: I18n,
    path: &str,
    timestamp: u64,
    task: &'a Task,
    marker: Element<'static, Message>,
    description: String,
    status: TaskStatus,
) -> Element<'a, Message> {
    let task_link = button(
        row![
            task_status_marker(status),
            container(SingleLineLabel::new(task.id.clone(), 12.0).shrink()).max_width(104).style(
                |theme| iced::widget::container::Style {
                    text_color: settings_muted_text_style(theme).color,
                    ..Default::default()
                }
            ),
            SingleLineLabel::new(task_title(task), 12.0),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([4, 5])
    .style(quiet_action)
    .on_press(
        TaskBoardMessage::OpenTaskDetail {
            project_path: path.to_owned(),
            task_id: task.id.clone(),
        }
        .into(),
    );
    row![
        container(marker).center_x(22),
        column![text(description).size(14).wrapping(text::Wrapping::WordOrGlyph), task_link,]
            .spacing(2)
            .width(Length::Fill),
        text(activity::time_label(i18n, timestamp)).size(12).style(settings_muted_text_style),
    ]
    .align_y(Alignment::Center)
    .spacing(8)
    .padding([6, 0])
    .width(Length::Fill)
    .into()
}

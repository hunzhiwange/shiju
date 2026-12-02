use super::style::{HEADER_HEIGHT, PANEL_INSET, SCROLL_INSET, muted_icon, quiet_action};
use crate::app::components::system_settings_common::{
    icon_svg, settings_divider, settings_muted_text_style, settings_toggle,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::board::{task_status_marker, task_title};
use desktop_task_board::work_views::{
    BuiltinWorkView, SIDEBAR_TASK_PAGE_SIZE, SidebarProjectPreview, SidebarProjectTask,
    SidebarWorkView, WorkSidebarMenu, WorkToolbarMenu,
};
use desktop_task_model::Task;
use desktop_ui_controls::{
    overlays::{PointBelowOverlay, SideOverlay},
    right_click_area::RightClickArea,
    single_line_label::SingleLineLabel,
    system_settings_common::{settings_divider_style, settings_panel_style},
};
use iced::widget::{Space, button, column, container, mouse_area, row, rule, scrollable, text};
use iced::{Alignment, Element, Font, Length, Padding};
use std::cmp::Reverse;

const VIEWS: [(BuiltinWorkView, Icon); 4] = [
    (BuiltinWorkView::MyTasks, Icon::PersonCircle),
    (BuiltinWorkView::AgentExecuting, Icon::Robot),
    (BuiltinWorkView::Subscribed, Icon::Bell),
    (BuiltinWorkView::AllTasks, Icon::ClipboardCheck),
];

pub(super) fn view(app: &App, width: f32) -> Element<'_, Message> {
    let project = app.navigation_tabs.project_path.as_deref().unwrap_or("");
    let board = &app.task_board;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let workflow = board.task_board_settings.workflow().or_else(|| {
        desktop_task_model::task_workflow_by_id(desktop_task_model::DEFAULT_TASK_WORKFLOW_ID)
    });
    let personal_ids = board.personal_tasks.get(project).map(Vec::as_slice).unwrap_or_default();
    let located = board
        .detail
        .locate_in_sidebar
        .then_some(board.task_board_viewing_logs.as_ref())
        .flatten()
        .filter(|task| !task.deleted);
    let located_pin = located.filter(|task| board.pinned_tasks.contains(&task.id));
    let mut content = column![].spacing(3);
    if let Some(task) = located.filter(|_| located_pin.is_none()) {
        content = content.push(task_entry(app, project, task));
    }
    let other_pins = board.task_board_tasks.iter().filter(|task| {
        !task.deleted
            && board.pinned_tasks.contains(&task.id)
            && located_pin.is_none_or(|located| located.id != task.id)
    });
    let mut pinned = located_pin.into_iter().chain(other_pins).peekable();
    if pinned.peek().is_some() {
        let pins = pinned.map(|task| {
            task_entry(app, project, task)
                .height(32)
                .padding([7.0, PANEL_INSET - SCROLL_INSET])
                .into()
        });
        let group = column![section(i18n.__("固定"))].spacing(2).extend(pins);
        content = content.push(container(group).padding(Padding::ZERO.bottom(10)));
    }
    content = content.push(view_section(app, i18n));
    for (view, icon) in VIEWS {
        let key = SidebarWorkView::Builtin(view);
        if board.hidden_work_sidebar_views.contains(&key) {
            continue;
        }
        let tasks = board.task_board_tasks.iter().filter(|task| {
            workflow.as_ref().is_some_and(|workflow| {
                view.matches(task, workflow, personal_ids, board.work_task_subscribed(task))
            })
        });
        content = content.push(view_group(
            app,
            key,
            i18n.__(view.label()),
            icon,
            board.work_project.is_none() && board.work_view == view && board.selected_work_view.is_none(),
            TaskBoardMessage::SelectWorkView(view),
            tasks,
        ));
    }
    let mut saved = board
        .saved_work_views
        .iter()
        .filter(|view| {
            !board.hidden_work_sidebar_views.contains(&SidebarWorkView::Saved(view.id.clone()))
        })
        .peekable();
    if saved.peek().is_some() {
        content = content.push(section(i18n.__("保存的视图")));
        for view in saved {
            let tasks = board.task_board_tasks.iter().filter(|task| {
                workflow.as_ref().is_some_and(|workflow| {
                    let context = board.work_filter_context(task, super::configured_work_agent(app, task));
                    view.matches(task, workflow, context)
                })
            });
            content = content.push(view_group(
                app,
                SidebarWorkView::Saved(view.id.clone()),
                &view.name,
                Icon::ListUl,
                board.selected_work_view.as_ref() == Some(&view.id),
                TaskBoardMessage::OpenSavedWorkView(view.id.clone()),
                tasks,
            ));
        }
    }
    let current = app.navigation_tabs.project_path.as_deref();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (header, rows) = super::project::managed_list(app, super::project::PROJECT_LIST, current);
        content = content.push(header).push(rows);
    }
    #[cfg(target_arch = "wasm32")]
    if !app.workspace_state.recent_projects.is_empty() {
        content = content
            .push(section(i18n.__("项目")))
            .push(super::project::navigation_rows(app, current, false));
    }
    let heading = container(
        text(i18n.__("工作"))
            .size(16)
            .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT }),
    )
    .height(HEADER_HEIGHT)
    .align_y(Alignment::Center)
    .padding([0.0, PANEL_INSET]);
    let scroll = scrollable(container(content).width(Length::Fill).padding(Padding {
        top: 8.0,
        bottom: 16.0,
        left: SCROLL_INSET,
        right: SCROLL_INSET,
    }))
    .id(super::WORK_SIDEBAR_SCROLL_ID)
    .direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::new().width(4).scroller_width(4),
    ))
    .width(Length::Fill)
    .height(Length::Fill);
    let sidebar = row![
        container(column![heading, scroll])
            .width(width)
            .height(Length::Fill)
            .style(super::style::sidebar_surface),
        container(Space::new()).width(1).height(Length::Fill).style(settings_divider_style),
    ]
    .height(Length::Fill)
    .into();
    #[cfg(not(target_arch = "wasm32"))]
    let sidebar = crate::app::components::workbench_sidebar::with_project_menu(
        app,
        super::project::PROJECT_LIST,
        sidebar,
    );
    sidebar
}

fn view_group<'a>(
    app: &'a App,
    key: SidebarWorkView,
    label: &str,
    icon: Icon,
    selected: bool,
    select: TaskBoardMessage,
    tasks: impl IntoIterator<Item = &'a Task>,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let board = &app.task_board;
    let mut tasks = tasks.into_iter().collect::<Vec<_>>();
    let expanded = board.work_sidebar_view_expanded(&key);
    let hovered = board.work_sidebar_hovered_view.as_ref() == Some(&key);
    let menu_open = board.work_sidebar_menu.as_ref().is_some_and(|menu| {
        menu.view == key && menu.task_id.is_none()
    });
    let show_controls = hovered || menu_open;
    let leading_icon = if show_controls {
        if expanded { Icon::ChevronDown } else { Icon::ChevronRight }
    } else {
        icon
    };
    let toggle = iced::widget::tooltip(
        icon_button(leading_icon, TaskBoardMessage::ToggleWorkSidebarView(key.clone())),
        container(text(i18n.__(if expanded { "收起" } else { "展开" })).size(12))
            .padding([4, 7])
            .style(desktop_ui_controls::tooltip::tooltip_dark_style),
        iced::widget::tooltip::Position::Top,
    );
    let select = button(SingleLineLabel::new(label.to_owned(), 13.0))
        .height(26)
        .padding([4, 0])
        .style(move |theme, status| {
            let mut style = super::style::navigation_button(theme, status, selected);
            if status != button::Status::Pressed {
                style.background = None;
            }
            style
        })
        .width(Length::Fill)
        .on_press(select.into());
    let trailing: Element<'_, Message> = if show_controls {
        let open =
            WorkSidebarMenu { view: key.clone(), task_id: None, position: app.cursor_position };
        icon_button(Icon::DotsThreeHorizontal, TaskBoardMessage::ShowWorkSidebarMenu(Some(open)))
    } else if board.work_sidebar_show_counts && !tasks.is_empty() {
        container(text(tasks.len().to_string()).size(12).style(settings_muted_text_style))
            .center_x(24)
            .into()
    } else {
        Space::new().width(24).into()
    };
    let header = mouse_area(
        container(row![toggle, select, trailing].spacing(4).align_y(Alignment::Center))
            .padding([2, 5])
            .width(Length::Fill)
            .style(move |theme| super::style::sidebar_view_surface(theme, selected, show_controls)),
    )
    .on_enter(TaskBoardMessage::HoverWorkSidebarView(key.clone(), true).into())
    .on_exit(TaskBoardMessage::HoverWorkSidebarView(key.clone(), false).into());
    let header = with_context(app, key.clone(), None, header.into(), || {
        let remove = menu_action(
            Icon::EyeSlash,
            i18n.__("从侧边栏移除"),
            TaskBoardMessage::SetSidebarWorkViewVisible(key.clone(), false),
        );
        container(remove).width(176).padding(5).style(settings_panel_style).into()
    });

    if !expanded {
        return header;
    }

    tasks.sort_by_key(|task| std::cmp::Reverse((task.updated_at_ms, task.created_at_ms)));
    let mut items = column![].spacing(1).width(Length::Fill);
    if tasks.is_empty() {
        let empty = if board.task_board_loading { "正在加载任务…" } else { "无任务" };
        items = items.push(
            container(text(i18n.__(empty)).size(12).style(settings_muted_text_style))
                .padding([4, 8]),
        );
    }

    let limit = board.work_sidebar_task_limits.get(&key).copied().unwrap_or(SIDEBAR_TASK_PAGE_SIZE);
    let remaining = tasks.len().saturating_sub(limit);
    let project = app.navigation_tabs.project_path.as_deref().unwrap_or("");
    for task in tasks.into_iter().take(limit) {
        items = items.push(with_context(
            app,
            key.clone(),
            Some(&task.id),
            task_entry(app, project, task).into(),
            || super::modals::build_context_menu(i18n, task.clone()),
        ));
    }
    if remaining > 0 {
        let label = format!("{}  {remaining}", i18n.__("加载更多"));
        items = items.push(menu_action(
            Icon::ChevronDown,
            label,
            TaskBoardMessage::LoadMoreSidebarWorkTasks(key),
        ));
    }
    column![header, task_branch(items)].spacing(2).into()
}

pub(super) fn project_group<'a>(
    app: &App,
    path: &str,
    name: &str,
    selected: bool,
    project_link: Element<'a, Message>,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let project = board.work_sidebar_projects.get(path);
    let expanded = project.is_some();
    let disclosure = super::detail::discussion::with_tooltip(
        icon_button(
            if expanded { Icon::ChevronDown } else { Icon::ChevronRight },
            TaskBoardMessage::ToggleSidebarProject(path.to_owned()),
        ),
        i18n.__(if expanded { "收起" } else { "展开" }),
    );
    let hint = i18n
        .format("在 %s 中新建任务", &[name.into()])
        .expect("valid project task creation tooltip");
    let create = iced::widget::tooltip(
        icon_button(Icon::Plus, TaskBoardMessage::CreateTaskInProject(path.to_owned())),
        text(hint).size(12),
        iced::widget::tooltip::Position::Top,
    )
    .gap(6)
    .padding(7)
    .style(desktop_ui_controls::tooltip::tooltip_dark_style);
    let header = container(row![disclosure, project_link, create].align_y(Alignment::Center))
        .width(Length::Fill)
        .padding([0, 4])
        .style(move |theme| super::style::sidebar_view_surface(theme, selected, false));
    let Some(project) = project else { return header.into() };

    let (tasks, remaining) = if selected {
        let mut tasks: Vec<_> =
            board.task_board_tasks.iter().filter(|task| !task.deleted && !task.archived).collect();
        tasks.sort_by_key(|task| Reverse((task.updated_at_ms, task.created_at_ms)));
        let remaining = tasks.len().saturating_sub(project.limit);
        let tasks = tasks
            .into_iter()
            .take(project.limit)
            .map(|task| {
                let unread = board.work_prefs_project.as_deref() == Some(path)
                    && board.work_task_unread(&task.id);
                SidebarProjectTask::from_task(task, unread)
            })
            .collect::<Vec<_>>();
        (tasks, remaining)
    } else if let Some(SidebarProjectPreview::Ready(tasks)) = &project.preview {
        (
            tasks.iter().take(project.limit).cloned().collect(),
            tasks.len().saturating_sub(project.limit),
        )
    } else {
        (Vec::new(), 0)
    };

    let mut items = column![].spacing(1).width(Length::Fill);
    if tasks.is_empty() {
        if matches!(project.preview.as_ref(), Some(SidebarProjectPreview::Failed)) {
            items = items.push(menu_action(
                Icon::ArrowClockwise,
                i18n.__("任务加载失败，重试"),
                TaskBoardMessage::ReloadSidebarProjectTasks(path.to_owned()),
            ));
        } else {
            let loading = if selected {
                board.task_board_loading
            } else {
                !matches!(project.preview.as_ref(), Some(SidebarProjectPreview::Ready(_)))
            };
            let label = i18n.__(if loading { "正在加载任务…" } else { "无任务" });
            items = items.push(
                container(text(label).size(12).style(settings_muted_text_style)).padding([4, 8]),
            );
        }
    }
    for task in tasks {
        let current = selected && board.task_board_editing_task_id.as_ref() == Some(&task.id);
        items = items.push(project_task_entry(i18n, path, task, current));
    }
    if remaining > 0 {
        items = items.push(menu_action(
            Icon::ChevronDown,
            format!("{}  {remaining}", i18n.__("加载更多")),
            TaskBoardMessage::LoadMoreSidebarProjectTasks(path.to_owned()),
        ));
    }
    column![header, task_branch(items)].spacing(2).into()
}

fn project_task_entry(
    i18n: I18n,
    path: &str,
    task: SidebarProjectTask,
    selected: bool,
) -> Element<'static, Message> {
    let unread: Element<'_, Message> = if task.unread {
        let dot = container(Space::new().width(7).height(7)).style(|theme: &iced::Theme| {
            container::Style {
                background: Some(theme.palette().primary.into()),
                border: iced::border::rounded(3.5),
                ..Default::default()
            }
        });
        super::detail::discussion::with_tooltip(dot, i18n.__("未读"))
    } else {
        Space::new().width(7).into()
    };
    button(
        row![task_status_marker(task.status), SingleLineLabel::new(task.title, 13.0), unread]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .height(26)
    .padding([4, 8])
    .style(move |theme, status| super::style::navigation_button(theme, status, selected))
    .width(Length::Fill)
    .on_press(
        TaskBoardMessage::OpenSidebarProjectTask {
            project_path: path.to_owned(),
            task_id: task.id,
        }
        .into(),
    )
    .into()
}

fn task_branch<'a>(items: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    row![
        rule::vertical(1).style(|theme: &iced::Theme| rule::Style {
            color: theme.palette().text.scale_alpha(0.10),
            ..rule::default(theme)
        }),
    ]
    .push(items)
    .height(Length::Shrink)
    .spacing(7)
    .padding(Padding::ZERO.left(17))
    .into()
}

fn task_entry<'a>(app: &App, project: &str, task: &Task) -> button::Button<'a, Message> {
    let current = app.task_board.task_board_editing_task_id.as_ref() == Some(&task.id);
    button(
        row![task_status_marker(task.status), SingleLineLabel::new(task_title(task), 13.0)]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .padding([4, 8])
    .style(move |theme, status| super::style::navigation_button(theme, status, current))
    .width(Length::Fill)
    .on_press(
        TaskBoardMessage::OpenTaskDetail {
            project_path: project.to_owned(),
            task_id: task.id.clone(),
        }
        .into(),
    )
}

fn with_context<'a>(
    app: &App,
    view: SidebarWorkView,
    task_id: Option<&str>,
    content: Element<'a, Message>,
    menu: impl FnOnce() -> Element<'a, Message>,
) -> Element<'a, Message> {
    let position = app
        .task_board
        .work_sidebar_menu
        .as_ref()
        .filter(|open| open.view == view && open.task_id.as_deref() == task_id)
        .map(|open| open.position);
    let task_id = task_id.map(str::to_owned);
    let content: Element<'_, _> = RightClickArea::new(
        content,
        Box::new(move |position| {
            TaskBoardMessage::ShowWorkSidebarMenu(Some(WorkSidebarMenu {
                view: view.clone(),
                task_id: task_id.clone(),
                position,
            }))
            .into()
        }),
    )
    .use_global_position()
    .into();
    if let Some(position) = position {
        PointBelowOverlay::new(content, menu())
            .show(true)
            .global_anchor(position)
            .gap(3.0)
            .capture_keyboard()
            .close_on_target_click(true)
            .on_close(TaskBoardMessage::ShowWorkSidebarMenu(None).into())
            .into()
    } else {
        content
    }
}

fn view_section(app: &App, i18n: I18n) -> Element<'_, Message> {
    let settings = if app.task_board.work_sidebar_views_hovered
        || app.task_board.work_toolbar_menu == Some(WorkToolbarMenu::SidebarViews)
    {
        manage_views_button(app, i18n)
    } else {
        Space::new().width(24).height(26).into()
    };
    let heading = row![
        section(i18n.__("视图")),
        Space::new().width(Length::Fill),
        settings,
        icon_button(Icon::Plus, TaskBoardMessage::CreateWorkView),
    ]
    .spacing(3)
    .align_y(Alignment::Center);
    mouse_area(heading)
        .on_enter(TaskBoardMessage::HoverWorkSidebarViews(true).into())
        .on_exit(TaskBoardMessage::HoverWorkSidebarViews(false).into())
        .into()
}

fn manage_views_button(app: &App, i18n: I18n) -> Element<'_, Message> {
    let board = &app.task_board;
    let open = board.work_toolbar_menu == Some(WorkToolbarMenu::SidebarViews);
    let trigger = icon_button(
        Icon::Sliders,
        TaskBoardMessage::ShowWorkToolbarMenu((!open).then_some(WorkToolbarMenu::SidebarViews)),
    );
    if !open {
        return trigger;
    }
    let switch = |name: &str, key: SidebarWorkView| {
        let visible = !board.hidden_work_sidebar_views.contains(&key);
        switch_row(name, visible, move |visible| {
            TaskBoardMessage::SetSidebarWorkViewVisible(key.clone(), visible).into()
        })
    };
    let builtins = VIEWS
        .into_iter()
        .map(|(view, _)| switch(i18n.__(view.label()), SidebarWorkView::Builtin(view)));
    let mut options = column![text(i18n.__("内置视图")).size(14)].spacing(7).extend(builtins);
    if !board.saved_work_views.is_empty() {
        options =
            options.push(settings_divider()).push(text(i18n.__("保存的视图")).size(14)).extend(
                board
                    .saved_work_views
                    .iter()
                    .map(|view| switch(&view.name, SidebarWorkView::Saved(view.id.clone()))),
            );
    }
    options = options.push(settings_divider()).push(switch_row(
        i18n.__("数量"),
        board.work_sidebar_show_counts,
        |visible| TaskBoardMessage::ShowWorkSidebarCounts(visible).into(),
    ));
    let menu = container(
        scrollable(container(options).width(Length::Fill).padding([0, 7]))
            .height(Length::Shrink)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            )),
    )
    .width(252)
    .max_height(380)
    .padding([12, 8])
    .style(settings_panel_style);
    SideOverlay::new(trigger, menu)
        .show(true)
        .gap(6.0)
        .align_y_start(true)
        .on_close(TaskBoardMessage::ShowWorkToolbarMenu(None).into())
        .into()
}

fn switch_row(
    label: &str,
    checked: bool,
    on_toggle: impl Fn(bool) -> Message + 'static,
) -> Element<'static, Message> {
    row![
        SingleLineLabel::new(label.to_owned(), 13.0),
        settings_toggle(checked).width(Length::Shrink).on_toggle(on_toggle),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

pub(super) fn compact_views(app: &App, i18n: I18n) -> Element<'_, Message> {
    let board = &app.task_board;
    let builtins = VIEWS.into_iter().filter_map(|(view, icon)| {
        (!board.hidden_work_sidebar_views.contains(&SidebarWorkView::Builtin(view))).then(|| {
            let selected = board.work_view == view && board.selected_work_view.is_none();
            compact_view(icon, i18n.__(view.label()), selected, TaskBoardMessage::SelectWorkView(view))
        })
    });
    let saved = board.saved_work_views.iter().filter_map(|view| {
        (!board.hidden_work_sidebar_views.contains(&SidebarWorkView::Saved(view.id.clone()))).then(
            || {
                compact_view(
                    Icon::ListUl,
                    &view.name,
                    board.selected_work_view.as_ref() == Some(&view.id),
                    TaskBoardMessage::OpenSavedWorkView(view.id.clone()),
                )
            },
        )
    });
    row(builtins.chain(saved).chain([
        manage_views_button(app, i18n),
        icon_button(Icon::Plus, TaskBoardMessage::CreateWorkView),
    ]))
    .spacing(4)
    .wrap()
    .into()
}

fn compact_view(
    icon: Icon,
    label: &str,
    selected: bool,
    message: TaskBoardMessage,
) -> Element<'_, Message> {
    button(
        row![icon_svg(icon, 13.0).style(muted_icon), text(label).size(12),]
            .spacing(5)
            .align_y(Alignment::Center),
    )
    .padding([6, 8])
    .style(move |theme, status| super::style::navigation_button(theme, status, selected))
    .on_press(message.into())
    .into()
}

fn icon_button(icon: Icon, message: TaskBoardMessage) -> Element<'static, Message> {
    button(container(icon_svg(icon, 14.0).style(muted_icon)).center(Length::Fill))
        .width(24)
        .height(26)
        .padding(0)
        .style(quiet_action)
        .on_press(message.into())
        .into()
}

fn menu_action(
    icon: Icon,
    label: impl Into<String>,
    message: TaskBoardMessage,
) -> Element<'static, Message> {
    button(row_label(icon, label, 12.0))
        .padding([6, 8])
        .style(|theme, status| super::style::navigation_button(theme, status, false))
        .width(Length::Fill)
        .on_press(message.into())
        .into()
}

fn section(label: &str) -> Element<'_, Message> {
    container(text(label).size(11).style(settings_muted_text_style)).padding([7, 11]).into()
}

fn row_label<'a>(icon: Icon, label: impl Into<String>, size: f32) -> Element<'a, Message> {
    row![icon_svg(icon, 14.0).style(muted_icon), SingleLineLabel::new(label.into(), size)]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
}

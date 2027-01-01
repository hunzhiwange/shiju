use super::system_settings_projects::project_avatar_for_path;
use crate::app::project_order::{self, ProjectList};
use crate::app::workbench_projects::{self, Event, SEARCH_INPUT};
use crate::app::{App, Message, Screen};
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::overlays::{BelowOverlay, PointBelowOverlay, SideOverlay};
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{
    icon_btn, icon_svg, icons::{icon_btn_style, icon_btn_svg_style}, settings_divider,
    settings_muted_text_style, settings_panel_style, settings_text_input, with_settings_modal_escape,
    theme::is_dark_theme,
};
use desktop_ui_controls::tooltip::{project_tooltip, tooltip_dark_style};
use desktop_workspace::project_order::view as project_drag;
use desktop_workspace::views::project::components::sessions_panel::project_title_label;
use iced::widget::{
    Column, Space, button, column, container, row, scrollable, svg, text, tooltip,
};
use iced::{Alignment, Color, Element, Length, Theme};

const PROJECT_LOGO_SIZE: f32 = 20.0;
const SIDEBAR_BUTTON_PADDING: [u16; 2] = [4, 6];

pub(crate) fn project_avatar<'a>(
    app: &App,
    name: &str,
    directory: &str,
) -> Element<'a, Message> {
    project_avatar_for_path(app, name, directory, PROJECT_LOGO_SIZE)
}

pub(crate) fn project_avatar_row<'a>(
    app: &App,
    list: ProjectList,
    name: String,
    directory: &'a str,
    id: Option<&'a str>,
    selected: bool,
    action: Option<Message>,
    tooltip_position: tooltip::Position,
) -> Element<'a, Message> {
    let badge = project_avatar(app, &name, directory);
    let mut content = row![badge, SingleLineLabel::new(name.clone(), 13.0)]
        .spacing(7)
        .align_y(Alignment::Center);
    let order = app.project_order.order();
    let pinned = order.is_some_and(|order| order.is_pinned(directory));
    if pinned {
        content = content.push(icon_svg(Icon::StarFill, 11.0).style(icon_btn_svg_style));
    }
    let drag = app.project_order.drag(list);
    let drag_message = |event| Message::ProjectOrdering(Box::new(project_order::Event::Drag(list, event)));
    let button = sidebar_button(content, action, selected).into();
    let button = if order.is_some() {
        let i18n = I18n::new(app.general_settings.desktop_locale);
        project_drag::with_handle(
            button,
            PROJECT_LOGO_SIZE,
            SIDEBAR_BUTTON_PADDING[1],
            i18n,
            directory,
            drag.as_ref(),
            drag_message,
        )
    } else {
        button
    };
    let button = project_tooltip(button, name, directory, tooltip_position);
    let row = RightClickArea::new(
        button,
        Box::new(move |point| {
            Message::WorkbenchProjects(Box::new(Event::OpenMenu(list, id.map(str::to_owned), directory.to_owned(), point)))
        }),
    )
    .preserve_on_right_click()
    .use_global_position()
    .into();
    let can_drop = drag.as_ref().zip(order)
        .is_some_and(|(drag, order)| order.is_pinned(drag.source) == pinned);
    project_drag::drop_target(row, directory, drag.as_ref(), can_drop, drag_message)
}

pub(crate) fn project_header<'a>(
    app: &'a App,
    list: ProjectList,
    refresh: Option<Message>,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let add = (refresh.is_some() && !app.workbench_projects.adding)
        .then_some(Message::WorkbenchProjects(Box::new(Event::Add(list))));
    let search = app.workbench_projects.search(list);
    let label = i18n.__("搜索项目");
    let close = Message::WorkbenchProjects(Box::new(Event::SearchClosed(list)));
    let search_button = if search.is_some() {
        project_header_button(Icon::X, i18n.__("收起搜索"), Some(close.clone()))
    } else {
        project_header_button(
            Icon::Search,
            label,
            Some(Message::WorkbenchProjects(Box::new(Event::SearchOpened(list)))),
        )
    };
    let sort_button = (matches!(
        list,
        ProjectList::Terminal
            | ProjectList::WorkspacePicker
            | ProjectList::GitWorkbenchPicker
            | ProjectList::TaskSettings
            | ProjectList::Page(Screen::GitWorkbench | Screen::CliWorkbench)
    ) || list.is_task_board())
    .then(|| {
        project_header_button(
            Icon::SortAlphaDown,
            i18n.__("按项目名称排序（A–Z）"),
            app.project_order
                .order()
                .is_some()
                .then_some(Message::ProjectOrdering(Box::new(project_order::Event::SortByName(list)))),
        )
    });
    let actions = row![search_button]
        .extend(sort_button)
        .push(project_header_button(
            Icon::ArrowClockwise,
            i18n.__("刷新"),
            refresh,
        ))
        .push(project_header_button(Icon::Plus, i18n.__("新增项目"), add))
        .spacing(3)
        .align_y(Alignment::Center)
        .wrap()
        .align_x(iced::alignment::Horizontal::Right);
    let header = sidebar_header(i18n.__("项目"), actions.into());
    let Some(search) = search else { return header };
    let input = settings_text_input(label, &search.query)
        .id(SEARCH_INPUT)
        .width(Length::Fill)
        .on_input(move |query| Message::WorkbenchProjects(Box::new(Event::SearchChanged(list, query))));
    let mut controls = row![input].spacing(3).align_y(Alignment::Center);
    if !search.query.is_empty() {
        controls = controls.push(icon_btn(
            Icon::Eraser,
            i18n.__("清空"),
            Some(Message::WorkbenchProjects(Box::new(Event::SearchChanged(list, String::new())))),
        ));
    }
    let search_row = container(controls).padding([2, 7]).width(Length::Fill);
    column![header, with_settings_modal_escape(search_row.into(), close)].into()
}

fn project_header_button(
    icon: Icon,
    label: &'static str,
    action: Option<Message>,
) -> Element<'static, Message> {
    let control = button(icon_svg(icon, 14.0).style(icon_btn_svg_style))
        .padding([4, 6])
        .style(icon_btn_style)
        .on_press_maybe(action);
    tooltip(control, text(label).size(12), tooltip::Position::Bottom)
        .gap(6)
        .padding(7)
        .style(tooltip_dark_style)
        .into()
}

pub(crate) fn project_query(app: &App, list: ProjectList) -> String {
    app.workbench_projects.search(list)
        .map_or_else(String::new, |search| search.query.trim().to_lowercase())
}

pub(crate) fn matches_project(query: &str, name: &str, directory: &str) -> bool {
    query.is_empty() || name.to_lowercase().contains(query) || directory.to_lowercase().contains(query)
}

pub(crate) fn workspace_project_title<'a>(
    app: &'a App,
    title: String,
    path: &str,
) -> Element<'a, Message> {
    if workbench_projects::workspace_picker_target(app, false) != Some(path) {
        return project_title_label(title).into();
    }

    let list = ProjectList::WorkspacePicker;
    let open = workbench_projects::workspace_picker_open_at(app, false);
    let change = |open| Message::WorkbenchProjects(Box::new(Event::WorkspacePickerChanged(open)));
    let icon = if open { Icon::ChevronUp } else { Icon::ChevronDown };
    let label: Element<'a, Message> = project_title_label(title).overflow_tooltip(!open).into();
    let anchor = button(
        row![
            label,
            icon_svg(icon, 11.0).style(icon_btn_svg_style),
        ]
        .spacing(5)
        .height(Length::Shrink)
        .align_y(Alignment::Center),
    )
    .on_press(change(!open))
    .padding([0, 8])
    .width(Length::Fill)
    .style(|theme, status| {
        let status = match status {
            button::Status::Hovered => button::Status::Active,
            status => status,
        };
        icon_btn_style(theme, status)
    });
    if !open {
        return anchor.into();
    }

    let refresh = (!app.workbench_projects.catalog_loading)
        .then_some(Message::WorkbenchProjects(Box::new(Event::RefreshWorkspace)));
    workspace_picker_popup(app, list, anchor.into(), path, refresh, change(false))
}

pub(crate) fn inline_git_project_picker<'a>(
    app: &'a App,
    title: String,
    path: &'a str,
) -> Element<'a, Message> {
    let can_open = workbench_projects::workspace_picker_target(app, true) == Some(path);
    let open = can_open && workbench_projects::workspace_picker_open_at(app, true);
    let change = |open| Message::WorkbenchProjects(Box::new(Event::InlineProjectPickerChanged(open)));
    let anchor = git_project_picker_anchor(
        app,
        title.clone(),
        path,
        open,
        can_open.then(|| change(!open)),
    );
    if !open {
        return project_tooltip(anchor, title, path, tooltip::Position::Bottom);
    }
    let refresh = (!app.workbench_projects.catalog_loading)
        .then_some(Message::WorkbenchProjects(Box::new(Event::RefreshWorkspace)));
    workspace_picker_popup(app, ProjectList::WorkspacePicker, anchor, path, refresh, change(false))
}

pub(crate) struct GitProjectPickerEntry<'a> {
    pub(crate) id: Option<&'a str>,
    pub(crate) name: String,
    pub(crate) directory: &'a str,
    pub(crate) selected: bool,
    pub(crate) action: Option<Message>,
}

pub(crate) fn git_project_picker_dropdown<'a>(
    app: &'a App,
    list: ProjectList,
    title: String,
    path: &'a str,
    open: bool,
    on_toggle: Option<Message>,
    on_close: Message,
    refresh: Option<Message>,
    loading: bool,
    error: Option<&'a str>,
    entries: Vec<GitProjectPickerEntry<'a>>,
) -> Element<'a, Message> {
    let anchor = git_project_picker_anchor(app, title.clone(), path, open, on_toggle);
    if !open {
        return project_tooltip(anchor, title, path, tooltip::Position::Bottom);
    }
    let mut rows = column![].spacing(3).width(Length::Fill);
    if entries.is_empty() {
        let i18n = I18n::new(app.general_settings.desktop_locale);
        let label = if loading {
            i18n.__("加载中")
        } else if error.is_some() {
            i18n.__("读取项目失败")
        } else if !project_query(app, list).is_empty() {
            i18n.__("未找到匹配的项目")
        } else {
            i18n.__("暂无项目")
        };
        rows = rows.push(sidebar_note(label));
    }
    for entry in entries {
        rows = rows.push(project_avatar_row(
            app,
            list,
            entry.name,
            entry.directory,
            entry.id,
            entry.selected,
            entry.action,
            tooltip::Position::Right,
        ));
    }
    if let Some(error) = error {
        rows = rows.push(sidebar_note(error).wrapping(iced::widget::text::Wrapping::Glyph));
    }
    project_picker_overlay(app, list, anchor, refresh, rows, on_close)
}

fn git_project_picker_anchor<'a>(
    app: &'a App,
    title: String,
    path: &str,
    open: bool,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let icon = if open { Icon::ChevronUp } else { Icon::ChevronDown };
    button(
        row![
            project_avatar(app, &title, path),
            container(SingleLineLabel::new(title, 15.0).shrink()).max_width(168.0),
            icon_svg(icon, 11.0).style(icon_btn_svg_style),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([3, 6])
    .on_press_maybe(on_press)
    .style(move |theme, status| {
        let palette = theme.extended_palette();
        let background = match status {
            button::Status::Pressed => Some(palette.background.strong.color.into()),
            button::Status::Hovered => Some(palette.background.weak.color.into()),
            _ if open => Some(palette.background.weak.color.into()),
            _ => None,
        };
        button::Style {
            background,
            border: iced::Border { width: 0.0, color: Color::TRANSPARENT, radius: 8.0.into() },
            text_color: theme.palette().text,
            ..Default::default()
        }
    })
    .into()
}

const WORKSPACE_PICKER_SCROLL: &str = "workspace-picker-scroll";
const WORKSPACE_PICKER_SELECTED: &str = "workspace-picker-selected";

pub(in crate::app) fn reveal_workspace_project() -> iced::Task<Message> {
    super::reveal_row::reveal(
        iced::widget::Id::new(WORKSPACE_PICKER_SCROLL),
        iced::widget::Id::new(WORKSPACE_PICKER_SELECTED),
        false,
    )
}

pub(crate) fn rail_project_picker<'a>(
    app: &'a App,
    trigger: Element<'a, Message>,
) -> Element<'a, Message> {
    let refresh = (!app.workbench_projects.catalog_loading)
        .then_some(Message::WorkbenchProjects(Box::new(Event::RefreshWorkspace)));
    let close = Message::Project(Box::new(
        crate::app::message::ProjectMessage::CodeProjectsMenuChanged(false),
    ));
    workspace_picker_popup(
        app,
        ProjectList::WorkspacePicker,
        trigger,
        app.navigation_tabs.project_path.as_deref().unwrap_or_default(),
        refresh,
        close,
    )
}

fn workspace_picker_popup<'a>(
    app: &'a App,
    list: ProjectList,
    anchor: Element<'a, Message>,
    path: &str,
    refresh: Option<Message>,
    on_close: Message,
) -> Element<'a, Message> {
    let projects = project_order::ordered_projects(app, list, true);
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
        rows = rows.push(sidebar_note(i18n.__(label)));
    }
    let catalog = app.workbench_projects.catalog();
    for (directory, name) in projects {
        let id = catalog
            .and_then(|catalog| catalog.get(directory))
            .map(|project| project.id.as_str());
        let row = project_avatar_row(
            app,
            list,
            name.to_owned(),
            directory,
            id,
            directory == path,
            Some(Message::WorkbenchProjects(Box::new(Event::WorkspaceProjectSelected(
                directory.to_owned(),
            )))),
            tooltip::Position::Right,
        );
        rows = rows.push(if directory == path {
            container(row).id(WORKSPACE_PICKER_SELECTED).width(Length::Fill).into()
        } else {
            row
        });
    }
    project_picker_overlay(app, list, anchor, refresh, rows, on_close)
}

fn project_picker_overlay<'a>(
    app: &'a App,
    list: ProjectList,
    anchor: Element<'a, Message>,
    refresh: Option<Message>,
    rows: Column<'a, Message>,
    on_close: Message,
) -> Element<'a, Message> {
    let scroll = vertical(rows).height(Length::Shrink);
    let scroll = if list == ProjectList::WorkspacePicker {
        scroll.id(WORKSPACE_PICKER_SCROLL)
    } else {
        scroll
    };
    let popup = container(column![project_header(app, list, refresh), scroll])
        .width(270)
        .max_height(320)
        .padding([6, 2])
        .style(settings_panel_style);
    let popup = with_project_menu(app, list, popup.into());
    if list == ProjectList::WorkspacePicker && app.navigation_mode.code_projects_menu_open {
        let editing = app.workbench_projects.search(list).is_some()
            || app.workbench_projects.menu(list).is_some();
        let popup = if editing {
            popup
        } else {
            with_settings_modal_escape(popup, on_close.clone())
        };
        let overlay = SideOverlay::new(anchor, popup)
            .show(true)
            .gap(10.0)
            .on_close(on_close.clone());
        return if editing || app.project_order.drag(list).is_some() {
            overlay.into()
        } else {
            overlay.on_mouse_exit(on_close).into()
        };
    }
    let overlay = BelowOverlay::new(anchor, popup)
        .show(true)
        .within_window()
        .gap(6.0)
        .capture_keyboard()
        .on_close(on_close);
    if app.workbench_projects.search(list).is_some() || app.workbench_projects.menu(list).is_some() {
        overlay.into()
    } else {
        overlay.dismiss_on_escape().into()
    }
}

pub(crate) fn with_project_menu<'a>(
    app: &App,
    list: ProjectList,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let menu = app.workbench_projects.menu(list);
    let popup = menu.map_or_else(|| Space::new().into(), |menu| project_menu(app, list, menu));
    let overlay = PointBelowOverlay::new(base, popup);
    let overlay = if list.is_task_board()
        || matches!(
            list,
            ProjectList::WorkspacePicker
                | ProjectList::GitWorkbenchPicker
                | ProjectList::TaskSettings
        )
    {
        overlay.within_window()
    } else {
        overlay
    };
    let overlay = if list == ProjectList::TaskSettings {
        overlay.capture_outside_click(true)
    } else {
        overlay
    };
    match menu {
        Some(menu) => overlay
            .show(true)
            .global_anchor(menu.point)
            .gap(3.0)
            .context_menu()
            .on_close(Message::WorkbenchProjects(Box::new(Event::CloseMenu)))
            .into(),
        None => overlay.into(),
    }
}

fn project_menu(
    app: &App,
    list: ProjectList,
    menu: &crate::app::workbench_projects::Menu,
) -> Element<'static, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let item = |icon, label, event| {
        let icon = icon_svg(icon, 15.0).style(|theme, _| svg::Style {
            color: is_dark_theme(theme).then_some(Color::WHITE),
        });
        sidebar_button(
            row![icon, text(label).size(13)].spacing(9).align_y(Alignment::Center),
            Some(Message::WorkbenchProjects(Box::new(event))), false,
        )
    };
    let mut items = column![item(Icon::Pencil, i18n.__("编辑项目"), Event::Edit)].spacing(3);
    if let Some(order) = app.project_order.order() {
        let pinned = order.is_pinned(&menu.directory);
        items = items.push(item(
            if pinned { Icon::Star } else { Icon::StarFill },
            if pinned { i18n.__("取消置顶") } else { i18n.__("置顶") },
            Event::TogglePin,
        ));
        let (up, down) = project_order::neighbors(app, list, &menu.directory);
        if up.is_some() {
            items = items.push(item(Icon::ArrowUp, i18n.__("上移"), Event::MoveUp));
        }
        if down.is_some() {
            items = items.push(item(Icon::ArrowDown, i18n.__("下移"), Event::MoveDown));
        }
    }
    items = items.push(item(Icon::Copy, i18n.__("复制路径"), Event::CopyPath));
    if let Some(label) = desktop_i18n::file_manager::open_directory_label() {
        items = items.push(item(Icon::FolderOpen, i18n.__(label), Event::OpenDirectory));
    }
    if !desktop_workspace::projects::is_builtin_workspace_project(&menu.directory) {
        items = items.push(settings_divider()).push(item(Icon::Trash, i18n.__("删除"), Event::Remove));
    }
    container(items).width(196).padding(5).style(settings_panel_style).into()
}

pub(crate) fn sidebar_section<'a>(
    header: Element<'a, Message>,
    rows: Column<'a, Message>,
) -> Element<'a, Message> {
    sidebar_section_with_style(header, rows, sidebar_surface)
}

pub(crate) fn sidebar_section_with_style<'a>(
    header: Element<'a, Message>,
    rows: Column<'a, Message>,
    style: impl Fn(&Theme) -> container::Style + 'a,
) -> Element<'a, Message> {
    container(column![header, vertical(rows).height(Length::Fill)])
        .style(style)
        .padding([2, 2])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub(crate) fn sidebar_header<'a>(
    title: &'static str,
    action: Element<'a, Message>,
) -> Element<'a, Message> {
    container(row![sidebar_note(title).width(Length::Fill), action].align_y(Alignment::Center))
        .padding([3, 7])
        .width(Length::Fill)
        .into()
}

pub(crate) fn sidebar_note(label: &str) -> iced::widget::Text<'_> {
    text(label).size(12).style(settings_muted_text_style)
}

pub(crate) fn sidebar_button<'a>(
    content: iced::widget::Row<'a, Message>,
    action: Option<Message>,
    selected: bool,
) -> button::Button<'a, Message> {
    button(content)
        .padding(SIDEBAR_BUTTON_PADDING)
        .width(Length::Fill)
        .on_press_maybe(action)
        .style(move |theme, status| {
            let mut style = icon_btn_style(theme, status);
            if selected && matches!(status, button::Status::Active | button::Status::Disabled) {
                style.background =
                    Some(theme.extended_palette().primary.base.color.scale_alpha(0.12).into());
            }
            style
        })
}

pub(crate) fn sidebar_surface(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(theme.extended_palette().background.base.color.into()),
        ..Default::default()
    }
}

pub(crate) fn vertical<'a>(content: Column<'a, Message>) -> scrollable::Scrollable<'a, Message> {
    scrollable(container(content).padding([2, 7]).width(Length::Fill)).direction(
        scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4)),
    )
}

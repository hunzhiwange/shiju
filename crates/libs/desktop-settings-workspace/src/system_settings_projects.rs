//! Project management and recent project list.
use desktop_assets::assets::Icon;
use desktop_ui_controls::{
    overlays::{BelowOverlay, PointBelowOverlay},
    right_click_area::RightClickArea,
    system_settings_common::*,
};
use desktop_i18n::I18n;
use desktop_workspace::project_order::{ProjectOrder, view::{self as project_drag, DragEvent, DragView}};
use iced::widget::{button, column, container, row, svg, text, text_input};
use iced::{Alignment, Element, Length, Point, Theme};
#[derive(Debug, Clone)]
pub enum Event {
    OpenRecentPressed(String), ProjectToolsMenuToggled(String), ProjectEditOpened(String),
    ProjectCopyPathPressed(String),
    OpenProjectDirectory(String),
    ProjectToolsMenuClosed, RecentProjectDeleteRequested(usize), RecentProjectDeleteCanceled,
    RecentProjectDeleteConfirmed(usize), OpenFolderPressed, RecentProjectQueryChanged(String),
    OpenProjectContextMenu(String, Point),
    ToggleProjectPin(String),
    SortProjectsByName,
    DragProject(DragEvent),
}
pub type Avatar<Host> = for<'a> fn(&'a str, &'a str, Option<&'a str>, Option<&'a str>, f32) -> Element<'a, Host>;
pub struct ViewState<'a> {
    pub project_path: &'a Option<String>,
    pub project_tools_menu_path: &'a Option<String>,
    pub recent_projects: &'a [String],
    pub recent_projects_edits: &'a [String],
    pub recent_project_delete_confirm_idx: Option<usize>,
    pub recent_project_query: &'a str,
    pub desktop_locale: config_ui::DesktopLocale,
    pub order: Option<&'a ProjectOrder>,
    pub drag: Option<DragView<'a>>,
    pub project_menu_anchor: Option<Point>,
}

fn quiet_button_style(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let background = match status {
        button::Status::Hovered => Some(palette.background.weak.color.scale_alpha(0.58).into()),
        button::Status::Pressed => Some(palette.background.strong.color.into()),
        _ => None,
    };
    button::Style {
        background,
        text_color: theme.palette().text,
        border: iced::Border { radius: 8.0.into(), ..Default::default() },
        ..Default::default()
    }
}

fn project_icon(icon: Icon) -> svg::Svg<'static> {
    icon_svg(icon, 15.0).style(|theme: &Theme, _| svg::Style {
        color: Some(theme.palette().text.scale_alpha(0.78)),
    })
}

fn menu_item<Host: Clone + 'static>(icon: Icon, label: &'static str, message: Host) -> Element<'static, Host> {
    button(row![project_icon(icon), text(label).size(13)].spacing(9).align_y(Alignment::Center))
        .padding([8, 9])
        .width(Length::Fill)
        .on_press(message)
        .style(quiet_button_style)
        .into()
}

fn project_row<'a, Host: Clone + 'static>(
    app: &ViewState<'_>,
    i18n: I18n,
    index: usize,
    path: &'a str,
    name: &'a str,
    map: fn(Event) -> Host,
    avatar: Avatar<Host>,
    appearance: &dyn Fn(&str) -> (Option<&'a str>, Option<&'a str>),
) -> Element<'a, Host> {
    let is_current = app.project_path.as_deref() == Some(path);
    let is_menu_open = app.project_tools_menu_path.as_deref() == Some(path);
    let pinned = app.order.is_some_and(|order| order.is_pinned(path));
    let (icon, color) = appearance(path);
    let logo_size = 44.0;
    let project_padding = [12, 14];
    let drag_message = |event| map(Event::DragProject(event));
    let mut summary = row![
        avatar(name, path, icon, color, logo_size),
        column![
            text(name).size(16).wrapping(text::Wrapping::None),
            text(path).size(12).wrapping(text::Wrapping::None).style(settings_muted_text_style),
        ]
        .spacing(3)
        .width(Length::Fill)
        .clip(true),
    ]
    .align_y(Alignment::Center)
    .spacing(12);
    if is_current {
        summary = summary.push(settings_value_badge(i18n.__("当前项目")));
    }
    if pinned {
        summary = summary.push(settings_value_badge(i18n.__("置顶")));
    }
    let project = button(summary.push(Element::from(project_icon(Icon::ChevronRight))))
        .clip(true)
        .padding(project_padding)
        .width(Length::Fill)
        .on_press(map(Event::OpenRecentPressed(path.to_owned())))
        .style(|theme, status| {
            let panel = settings_panel_style(theme);
            let mut style = quiet_button_style(theme, status);
            style.border.radius = panel.border.radius;
            style.snap = panel.snap;
            style
        });
    let project = if app.order.is_some() {
        project_drag::with_handle(
            project.into(),
            logo_size,
            project_padding[1],
            i18n,
            path,
            app.drag.as_ref(),
            drag_message,
        )
    } else {
        project.into()
    };

    let trigger = icon_btn(
        Icon::DotsThreeVertical,
        i18n.__("项目操作"),
        Some(map(Event::ProjectToolsMenuToggled(path.to_owned()))),
    );
    let removable = !desktop_workspace::projects::is_builtin_workspace_project(path);
    let menu = is_menu_open.then(|| {
        let mut items = column![
            menu_item(
                Icon::Pencil,
                i18n.__("编辑项目"),
                map(Event::ProjectEditOpened(path.to_owned())),
            ),
            menu_item(
                Icon::Copy,
                i18n.__("复制路径"),
                map(Event::ProjectCopyPathPressed(path.to_owned())),
            ),
        ]
        .spacing(3);
        if let Some(label) = desktop_i18n::file_manager::open_directory_label() {
            items = items.push(menu_item(
                Icon::FolderOpen,
                i18n.__(label),
                map(Event::OpenProjectDirectory(path.to_owned())),
            ));
        }
        if app.order.is_some() {
            items = items.push(menu_item(
                if pinned { Icon::Star } else { Icon::StarFill },
                if pinned { i18n.__("取消置顶") } else { i18n.__("置顶") },
                map(Event::ToggleProjectPin(path.to_owned())),
            ));
        }
        if removable {
            items = items.push(settings_divider()).push(menu_item(
                Icon::Trash,
                i18n.__("删除"),
                map(Event::RecentProjectDeleteRequested(index)),
            ));
        }
        container(items)
            .width(196)
            .padding(5)
            .style(settings_panel_style)
    });
    let (actions, context_menu) = match (menu, app.project_menu_anchor) {
        (Some(menu), Some(point)) => (trigger, Some((menu, point))),
        (Some(menu), None) => (
            BelowOverlay::new(trigger, menu)
                .show(true)
                .gap(4.0)
                .dismiss_on_escape()
                .on_close(map(Event::ProjectToolsMenuClosed))
                .into(),
            None,
        ),
        (None, _) => (trigger, None),
    };
    let line = row![project, container(actions).padding(iced::padding::right(8))]
        .align_y(Alignment::Center)
        .spacing(6);
    let line: Element<'a, Host> = RightClickArea::new(
        line.into(),
        Box::new(move |point| map(Event::OpenProjectContextMenu(path.to_owned(), point))),
    )
    .preserve_on_right_click()
    .use_global_position()
    .into();
    let line = if let Some((menu, point)) = context_menu {
        PointBelowOverlay::new(line, menu)
            .show(true)
            .global_anchor(point)
            .gap(4.0)
            .close_on_target_click(true)
            .capture_keyboard()
            .on_close(map(Event::ProjectToolsMenuClosed))
            .into()
    } else {
        line
    };
    let mut entry = column![line];

    if removable && app.recent_project_delete_confirm_idx == Some(index) {
        entry = entry.push(settings_divider()).push(
            container(
                row![
                    text(i18n.__("确认删除该项目？")).size(13).width(Length::Fill),
                    button(text(i18n.__("取消")).size(13))
                        .on_press(map(Event::RecentProjectDeleteCanceled))
                        .padding([7, 10])
                        .style(rounded_action_btn_style),
                    button(text(i18n.__("确认删除")).size(13))
                        .on_press(map(Event::RecentProjectDeleteConfirmed(
                            index
                        )))
                        .padding([7, 10])
                        .style(danger_action_btn_style),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([10, 14]),
        );
    }
    let entry = container(entry)
        .width(Length::Fill)
        .style(move |theme| {
            let mut style = settings_panel_style(theme);
            if is_current {
                style.border.color = theme.palette().primary;
            }
            style
        })
        .into();
    let can_drop = app.drag.as_ref().zip(app.order)
        .is_some_and(|(drag, order)| order.is_pinned(drag.source) == pinned);
    project_drag::drop_target(entry, path, app.drag.as_ref(), can_drop, drag_message)
}

pub fn matching_projects<'a>(
    paths: &'a [String],
    labels: &'a [String],
    query: &str,
) -> impl Iterator<Item = (usize, &'a str, &'a str)> {
    paths.iter().enumerate().filter_map(move |(index, path)| {
        let name = labels.get(index)
            .map(|name| name.trim())
            .filter(|name| !name.is_empty())
            .or_else(|| std::path::Path::new(path).file_name().and_then(|name| name.to_str()))
            .unwrap_or(path);
        (query.is_empty() || name.to_lowercase().contains(query) || path.to_lowercase().contains(query))
            .then_some((index, path.as_str(), name))
    })
}

/// 渲染项目管理和搜索。
pub fn view<'a, Host: Clone + 'static>(app: &ViewState<'a>, map: fn(Event) -> Host, avatar: Avatar<Host>, appearance: &dyn Fn(&str) -> (Option<&'a str>, Option<&'a str>)) -> Element<'a, Host> {
    let i18n = I18n::new(app.desktop_locale);
    let open_folder = button(text(i18n.__("打开项目")).size(SETTINGS_CONTROL_TEXT_SIZE))
        .on_press(map(Event::OpenFolderPressed))
        .padding([8, 14])
        .style(primary_action_btn_style);

    let search = text_input(i18n.__("搜索项目"), app.recent_project_query)
        .on_input(move |query| map(Event::RecentProjectQueryChanged(query)))
        .padding(SETTINGS_CONTROL_PADDING)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(settings_text_input_style)
        .width(Length::Fill);
    let search = settings_group_card(
        container(row![project_icon(Icon::Search), search].spacing(10).align_y(Alignment::Center))
            .padding([14, 0]),
    );

    let query = app.recent_project_query.trim().to_lowercase();
    let mut projects = column![].spacing(8);
    let mut matches: Vec<_> = matching_projects(app.recent_projects, app.recent_projects_edits, &query)
        .collect();
    if let Some(order) = app.order {
        order.sort(&mut matches, |(_, path, _)| path);
    }
    let count = matches.len();
    for (index, path, name) in matches {
        projects = projects.push(project_row(app, i18n, index, path, name, map, avatar, appearance));
    }
    if count == 0 {
        let (label, glyph) = if app.recent_projects.is_empty() {
            (i18n.__("暂无最近项目"), Icon::FolderOpen)
        } else {
            (i18n.__("没有匹配的项目"), Icon::Search)
        };
        projects = projects.push(
            container(
                column![
                    container(project_icon(glyph))
                        .center_x(44)
                        .center_y(44)
                        .style(settings_icon_tile_style),
                    text(label).size(14).style(settings_muted_text_style),
                ]
                .spacing(10)
                .align_x(Alignment::Center),
            )
            .center_x(Length::Fill)
            .padding([22, 12])
            .style(settings_panel_style),
        );
    }
    let list_heading = row![
        text(i18n.__("项目")).size(17).width(Length::Fill),
        settings_value_badge(count),
        icon_btn(
            Icon::SortAlphaDown,
            i18n.__("按项目名称排序（A–Z）"),
            app.order.is_some().then(|| map(Event::SortProjectsByName)),
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let heading = settings_page_heading(
        i18n.__("项目管理"),
        i18n.__("选择文件夹开始一个项目，或从下方最近项目继续。"),
    );

    column![
        row![container(heading).width(Length::Fill), open_folder]
            .spacing(12)
            .align_y(Alignment::Center),
        column![search, column![settings_group_header(list_heading), projects].spacing(10)].spacing(8),
    ]
    .spacing(16)
    .width(Length::Fill)
    .into()
}

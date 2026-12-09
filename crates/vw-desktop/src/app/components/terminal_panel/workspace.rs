use desktop_assets::assets::Icon;
use desktop_terminal::terminal_panel::{
    TAB_HEIGHT, TAB_TOOLBAR_BUTTON_WIDTH, rename_overlay, tab_context_menu,
};
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::system_settings_common::icons::{icon_btn_style, icon_btn_svg_style};
use desktop_ui_controls::system_settings_common::{
    icon_svg, settings_divider, settings_divider_style,
};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{
    Space, button, column, container, pane_grid, row, scrollable, svg, text, tooltip,
};
use iced::{Alignment, Border, Element, Length, Theme};

use super::group_tab;
use crate::app::cli_workbench::{self, Event, Surface};
use crate::app::components::sidebar_divider::with_sidebar_divider;
use crate::app::components::workbench_sidebar::{
    matches_project, project_avatar_row, project_header, project_query, sidebar_note,
    sidebar_section, with_project_menu,
};
use crate::app::message::TerminalMessage;
use crate::app::project_order::ProjectList;
use crate::app::project_switcher::Destination;
use crate::app::workbench_projects;
use crate::app::{App, Message};

pub(super) fn view<'a>(
    app: &'a App,
    group: u64,
    resource_tab: bool,
    local_panes: impl Fn() -> Element<'a, Message>,
) -> Element<'a, Message> {
    let choose_project = app.terminal_project_path().is_none();
    let terminal = || {
        let mut terminal = column![].width(Length::Fill).height(Length::Fill);
        if !choose_project {
            terminal = terminal.push(group_bar(app, group, resource_tab)).push(settings_divider());
        }
        if let Some(gateway) = cli_workbench::terminal_gateway_view(app, group, resource_tab) {
            return terminal.push(gateway);
        }
        if let Some(tabs) = cli_workbench::terminal_gateway_tabs(app, group) {
            terminal = terminal.push(tabs).push(settings_divider());
        }
        terminal.push(
            container(local_panes())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(settings_divider_style),
        )
    };
    let content = if resource_tab || (app.terminal_projects_collapsed && !choose_project) {
        terminal().into()
    } else {
        let grid = pane_grid::PaneGrid::new(&app.terminal_projects_layout, |_, main, _| {
            pane_grid::Content::new(if *main { terminal().into() } else { projects(app) })
        });
        let grid = with_sidebar_divider(grid, |event| {
            Message::WorkbenchProjects(workbench_projects::Event::ResizeTerminalSidebar(event))
        })
        .min_size(0);
        container(grid).style(settings_divider_style).into()
    };
    if group == app.terminal.active_group()
        && let Some((_, draft)) = &app.terminal.group_rename
    {
        return rename_overlay(
            content,
            app.general_settings.desktop_locale,
            app.terminal.height < 190.0,
            ("重命名分屏组", draft),
            (
                Message::Terminal(TerminalMessage::RenameGroupCancel),
                Message::Terminal(TerminalMessage::RenameGroupSave),
            ),
            |value| Message::Terminal(TerminalMessage::RenameGroupChanged(value)),
        );
    }
    content
}

fn group_bar(app: &App, group: u64, resource_tab: bool) -> Element<'_, Message> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let (icon, label) = if app.terminal_projects_collapsed {
        (Icon::LayoutSidebarReverse, i18n.__("展开侧边栏"))
    } else {
        (Icon::LayoutSidebar, i18n.__("收起侧边栏"))
    };
    let open_workbench = Message::WorkbenchProjects(workbench_projects::Event::SwitchSurface(
        app.navigation_tabs.screen,
        Destination::WorkbenchFromDock,
    ));
    let mut groups = row![].spacing(4).align_y(Alignment::Center);
    let resource_group = app.terminal.resource_group();
    let group_ids: Vec<_> = app.terminal.groups().map(|(id, _)| id).filter(|&id| {
        if resource_tab { id == group } else { Some(id) != resource_group }
    }).collect();
    let can_close = group_ids.len() > 1;
    for &id in &group_ids {
        let selected = id == group;
        let close = (selected && can_close).then(|| {
            container(icon_button(
                Icon::X,
                i18n.__("关闭分屏组"),
                Message::Terminal(TerminalMessage::CloseGroup(id)),
            ))
            .center_x(TAB_TOOLBAR_BUTTON_WIDTH)
            .center_y(TAB_HEIGHT)
            .into()
        });
        let tab = group_tab(
            group_title(app, id),
            selected,
            (!selected).then_some(Message::Terminal(TerminalMessage::SelectGroup(id))),
            close,
            [],
        );
        groups = groups.push(Element::new(
            RightClickArea::new(
                tab,
                Box::new(move |point| Message::Terminal(TerminalMessage::GroupMenuOpen(id, point))),
            )
            .use_global_position(),
        ));
    }

    let groups = scrollable(groups)
        .direction(scrollable::Direction::Horizontal(scrollbar()))
        .width(Length::Fill);
    let controls = row![]
        .extend((!resource_tab).then(|| {
            icon_button(icon, label, Message::Terminal(TerminalMessage::ToggleProjects))
        }))
        .push(icon_button(Icon::Grid1x2, i18n.__("我的工作台"), open_workbench))
        .push(icon_button(
            Icon::Globe,
            i18n.__("SSH 连接"),
            Surface::Terminal.message(Event::OpenSsh),
        ));
    let strip = container(
        controls
            .push(groups)
            .push(icon_button(
                Icon::Plus,
                i18n.__("新建分屏组"),
                Message::Terminal(TerminalMessage::NewGroup),
            ))
            .align_y(Alignment::Center)
            .spacing(4),
    )
    .width(Length::Fill)
    .padding([2, 7])
    .style(surface);
    let group_menu = app.terminal.group_menu.filter(|_| group == app.terminal.active_group());
    let (menu, point) = match group_menu {
        Some((id, point)) => (
            tab_context_menu(
                app.general_settings.desktop_locale,
                Message::Terminal(TerminalMessage::RenameGroupStart(
                    id,
                    group_title(app, id).to_owned(),
                )),
                can_close.then_some(Message::Terminal(TerminalMessage::CloseGroup(id))),
                &group_ids,
                id,
                |scope| Message::Terminal(TerminalMessage::CloseGroups(id, scope)),
            ),
            point,
        ),
        None => (Space::new().into(), iced::Point::ORIGIN),
    };
    PointBelowOverlay::new(strip, menu)
        .show(group_menu.is_some())
        .global_anchor(point)
        .gap(2.0)
        .close_on_target_click(true)
        .capture_keyboard()
        .on_close(Message::Terminal(TerminalMessage::GroupMenuClose))
        .into()
}

fn group_title(app: &App, id: u64) -> &str {
    app.terminal
        .group_name(id)
        .or_else(|| {
            app.terminal_project_path()?
                .trim_end_matches(['/', '\\'])
                .rsplit(['/', '\\'])
                .find(|name| !name.trim().is_empty())
        })
        .unwrap_or_else(|| {
            crate::app::i18n::I18n::new(app.general_settings.desktop_locale).__("终端")
        })
}

fn projects(app: &App) -> Element<'_, Message> {
    let current = app.terminal_project_path();
    let list = ProjectList::Terminal;
    let query = project_query(app, list);
    let mut matches: Vec<_> = app.workbench_projects.catalog().into_iter()
        .flat_map(|projects| projects.values())
        .filter(|project| matches_project(&query, &project.name, &project.directory))
        .collect();
    app.project_order.sort(&mut matches, |project| &project.directory);
    let local_gateway = crate::app::config::gateway_client_endpoint().is_loopback();
    let mut items = column![].spacing(3);
    if matches.is_empty() {
        let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
        let label = if app.workbench_projects.catalog_loading {
            "加载中"
        } else if !query.is_empty() {
            "未找到匹配的项目"
        } else {
            "暂无项目"
        };
        items = items.push(sidebar_note(i18n.__(label)));
    }
    for project in matches {
        let path = project.directory.as_str();
        let selected = current == Some(path);
        items = items.push(project_avatar_row(
            app,
            list,
            project.name.clone(),
            path,
            Some(&project.id),
            selected,
            (local_gateway && !selected)
                .then(|| Message::Terminal(TerminalMessage::SelectProject(path.to_owned()))),
            tooltip::Position::Right,
        ));
    }

    let refresh = Message::WorkbenchProjects(workbench_projects::Event::RefreshTerminal);
    with_project_menu(app, list, sidebar_section(project_header(app, list, Some(refresh)), items))
}

fn scrollbar() -> scrollable::Scrollbar {
    scrollable::Scrollbar::new().width(4).scroller_width(4)
}

fn surface(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(theme.extended_palette().background.base.color.into()),
        ..Default::default()
    }
}

fn icon_button(icon: Icon, label: &'static str, message: Message) -> Element<'static, Message> {
    let glyph = icon_svg(icon, 14.0).style(move |theme: &Theme, status| {
        let mut style = icon_btn_svg_style(theme, status);
        if matches!(icon, Icon::X) && matches!(status, svg::Status::Hovered) {
            style.color = Some(theme.extended_palette().danger.base.color);
        }
        style
    });
    let glyph = container(glyph).center_x(27).center_y(24);
    let control = button(glyph).on_press(message).padding(0).style(|theme, status| {
        button::Style { border: Border::default().rounded(5), ..icon_btn_style(theme, status) }
    });
    tooltip(control, text(label).size(12), tooltip::Position::Bottom)
        .gap(5)
        .padding(6)
        .style(tooltip_dark_style)
        .into()
}

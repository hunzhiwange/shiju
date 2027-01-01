use desktop_assets::assets::Icon;
use desktop_terminal::terminal_panel::{rename_overlay, tab_context_menu};
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_ui_controls::system_settings_common::icons::{icon_btn_style, icon_btn_svg_style};
use desktop_ui_controls::system_settings_common::{
    icon_svg, settings_divider, settings_divider_style,
};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{Space, button, column, container, pane_grid, row, svg, text, tooltip};
use iced::{Alignment, Border, Element, Length, Theme};

use super::{group_strip, group_tab};
use crate::app::cli_workbench::{self, Event, Surface};
use crate::app::components::sidebar_divider::with_sidebar_divider;
use crate::app::components::top_bar::xp_bliss::Surfaces;
use crate::app::components::workbench_sidebar::{
    matches_project, project_avatar_row, project_header, project_query, sidebar_note,
    sidebar_section_with_style, sidebar_surface, with_project_menu,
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
    let xp = Surfaces::active(app);
    let terminal = || {
        let mut terminal = column![].width(Length::Fill).height(Length::Fill);
        if !choose_project {
            let divider = xp.map_or_else(settings_divider, |skin| skin.divider().into());
            terminal = terminal.push(group_bar(app, group, resource_tab, xp)).push(divider);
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
            pane_grid::Content::new(if *main { terminal().into() } else { projects(app, xp) })
        });
        let grid = with_sidebar_divider(grid, |event| {
            Message::WorkbenchProjects(Box::new(workbench_projects::Event::ResizeTerminalSidebar(event)))
        })
        .min_size(0);
        container(grid)
            .style(move |theme| {
                xp.map_or_else(
                    || settings_divider_style(theme),
                    |skin| container::background(skin.edge()),
                )
            })
            .into()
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
                Message::Terminal(Box::new(TerminalMessage::RenameGroupCancel)),
                Message::Terminal(Box::new(TerminalMessage::RenameGroupSave)),
            ),
            |value| Message::Terminal(Box::new(TerminalMessage::RenameGroupChanged(value))),
        );
    }
    content
}

fn group_bar(app: &App, group: u64, resource_tab: bool, xp: Option<Surfaces>) -> Element<'_, Message> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let (icon, label) = if app.terminal_projects_collapsed {
        (Icon::LayoutSidebarReverse, i18n.__("展开侧边栏"))
    } else {
        (Icon::LayoutSidebar, i18n.__("收起侧边栏"))
    };
    let open_workbench = Message::WorkbenchProjects(Box::new(workbench_projects::Event::SwitchSurface(
        app.navigation_tabs.screen,
        Destination::WorkbenchFromDock,
    )));
    let resource = resource_tab.then(|| app.terminal.group_resource(group)).flatten();
    let group_ids: Vec<_> = app.terminal.group_ids_for_resource(resource).collect();
    let can_close = group_ids.len() > 1;
    let groups = group_ids
        .iter()
        .map(|&id| {
            let selected = id == group;
            group_tab(
                group_title(app, id).to_owned(),
                selected,
                Message::Terminal(Box::new(TerminalMessage::SelectGroup(id))),
                can_close.then_some(Message::Terminal(Box::new(TerminalMessage::CloseGroup(id)))),
                i18n.__("关闭分屏组"),
                Vec::new,
                move |point| Message::Terminal(Box::new(TerminalMessage::GroupMenuOpen(id, point))),
            )
        })
        .collect();
    let new_group = Message::Terminal(Box::new(TerminalMessage::NewGroup));
    let groups = group_strip(
        &app.terminal.panes.instance,
        &group_ids,
        groups,
        i18n.__("更多分屏组"),
        new_group.clone(),
        |source, target| Message::Terminal(Box::new(TerminalMessage::MoveGroup(source, target))),
    );
    let controls =
        row![]
            .extend((!resource_tab).then(|| {
                icon_button(icon, label, Message::Terminal(Box::new(TerminalMessage::ToggleProjects)))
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
            .push(icon_button(Icon::Plus, i18n.__("新建分屏组"), new_group))
            .align_y(Alignment::Center)
            .spacing(4),
    )
    .width(Length::Fill)
    .padding([2, 7])
    .style(move |theme| xp.map_or_else(|| sidebar_surface(theme), Surfaces::toolbar));
    let group_menu = app.terminal.group_menu.filter(|_| group == app.terminal.active_group());
    let (menu, point) = match group_menu {
        Some((id, point)) => (
            tab_context_menu(
                app.general_settings.desktop_locale,
                Message::Terminal(Box::new(TerminalMessage::RenameGroupStart(
                    id,
                    group_title(app, id).to_owned(),
                ))),
                Some(Message::Terminal(Box::new(TerminalMessage::DuplicateGroup(id)))),
                can_close.then_some(Message::Terminal(Box::new(TerminalMessage::CloseGroup(id)))),
                &group_ids,
                id,
                Some(&|target| Message::Terminal(Box::new(TerminalMessage::MoveGroup(id, target)))),
                |scope| Message::Terminal(Box::new(TerminalMessage::CloseGroups(id, scope))),
            ),
            point,
        ),
        None => (Space::new().into(), iced::Point::ORIGIN),
    };
    PointBelowOverlay::new(strip, menu)
        .show(group_menu.is_some())
        .global_anchor(point)
        .gap(2.0)
        .context_menu()
        .on_close(Message::Terminal(Box::new(TerminalMessage::GroupMenuClose)))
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

fn projects(app: &App, xp: Option<Surfaces>) -> Element<'_, Message> {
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
                .then(|| Message::Terminal(Box::new(TerminalMessage::SelectProject(path.to_owned())))),
            tooltip::Position::Right,
        ));
    }

    let refresh = Message::WorkbenchProjects(Box::new(workbench_projects::Event::RefreshTerminal));
    let sidebar = sidebar_section_with_style(
        project_header(app, list, Some(refresh)),
        items,
        move |theme| xp.map_or_else(|| sidebar_surface(theme), Surfaces::sidebar),
    );
    with_project_menu(app, list, sidebar)
}

pub(super) fn icon_button(
    icon: Icon,
    label: &'static str,
    message: Message,
) -> Element<'static, Message> {
    let glyph = icon_svg(icon, 14.0).style(move |theme: &Theme, status| {
        let mut style = icon_btn_svg_style(theme, status);
        if matches!(icon, Icon::X) && matches!(status, svg::Status::Hovered) {
            style.color = Some(theme.extended_palette().danger.base.color);
        }
        style
    });
    let glyph = container(glyph).center_x(27).center_y(24);
    let control = button(glyph).on_press(message).padding(0).style(|theme, status| button::Style {
        border: Border::default().rounded(5),
        ..icon_btn_style(theme, status)
    });
    tooltip(control, text(label).size(12), tooltip::Position::Bottom)
        .gap(5)
        .padding(6)
        .style(tooltip_dark_style)
        .into()
}

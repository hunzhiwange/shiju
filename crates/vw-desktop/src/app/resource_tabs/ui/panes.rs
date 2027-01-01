use super::super::PaneMenu;
use super::{Event, Kind, find, icon, icon_button, message, tab_tooltip, title};
use crate::app::message::ViewMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_navigation::components::tab_bar::SPLIT_DIRECTIONS;
use desktop_navigation::components::top_bar::widgets::{
    menu_container, menu_item_icon_btn_with_action, menu_separator,
};
use desktop_navigation::panel::tabs::{TabGroup, TabShortcut, parse_work_resource_tab_id};
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::system_settings_common::{inactive_pane, settings_divider_style};
use desktop_ui_controls::tab_overflow;
use desktop_ui_controls::tab_panes::{self, GridAction, TAB_HEADER_HEIGHT, TabPane};
use iced::widget::pane_grid::Pane;
use iced::widget::{Space, column, container, row};
use iced::{Alignment, Element, Length, Point, Theme};
use std::rc::Rc;

pub(crate) fn group_view<'a>(app: &'a App, group: &'a TabGroup) -> Element<'a, Message> {
    let nav = &app.navigation_tabs;
    let grid = tab_panes::view(
        &group.panes,
        128.0,
        None,
        Some(move |pane| match group.selected(pane) {
            Some(id) if nav.active_tab_id.as_deref() != Some(id) => {
                Message::View(Box::new(ViewMessage::TabSelected(id.to_owned())))
            }
            _ => Message::None,
        }),
        move |action| message(Event::PaneGrid(group.panes.instance.clone(), action)),
        move |pane, state, _, width| {
            if group.panes.grid.maximized().is_some_and(|max| max != pane) {
                return (Space::new().into(), Space::new().into());
            }
            let Some(id) = group.selected(pane) else {
                return (Space::new().into(), Space::new().into());
            };
            let header = header(app, group, pane, state, id, width);
            let Some(tab) = nav.open_tabs.iter().find(|tab| tab.id == id) else {
                return (header, Space::new().into());
            };
            let selected = nav.active_tab_id.as_deref() == Some(id);
            let resource = parse_work_resource_tab_id(id);
            let screen = if selected { nav.screen } else { tab.screen };
            let body = if !selected
                && let Some(path) = desktop_navigation::panel::project_workspace::project_path(tab)
                && nav.project_path.as_deref() != Some(path)
            {
                crate::app::resource_tabs::chat::project_view(app, path)
            } else {
                app.view_tab_page(screen, Some(id))
            };
            let kind = resource.and_then(|id| find(app, id)).map(|tab| &tab.kind);
            let launcher = matches!(kind, Some(Kind::New(_) | Kind::Browser(_)));
            let body = if selected || launcher {
                body
            } else {
                inactive_pane(body, needs_layout_events(screen, kind).then_some(layout_event))
            };
            // Scope queued UI events to this pane, but leave layout reports unwrapped.
            let instance = group.panes.instance.clone();
            let owner = id.to_owned();
            let body = body.map(move |event| {
                if matches!(event, Message::None | Message::PreviewEditorUnfocused { .. })
                    || layout_event(&event)
                {
                    event
                } else {
                    Message::ForPane(Box::new(instance.clone()), owner.clone(), Box::new(event))
                }
            });
            let body =
                container(body).width(Length::Fill).height(Length::Fill).clip(true).style(surface);
            let body = pane_area(id, body.into());
            let body = if selected {
                body
            } else {
                let instance = group.panes.instance.clone();
                let owner = id.to_owned();
                body.on_child_right_click(move || {
                    message(Event::FocusPane(instance.clone(), owner.clone()))
                })
            };
            (pane_area(id, header).into(), body.into())
        },
    );
    context_overlay(app, container(grid).style(settings_divider_style).into())
}

fn needs_layout_events(screen: crate::app::Screen, kind: Option<&Kind>) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    if screen == crate::app::Screen::ShijuApps {
        return true;
    }
    screen == crate::app::Screen::Project && matches!(kind, None | Some(Kind::Terminal(_)))
}

fn layout_event(message: &Message) -> bool {
    match message {
        Message::View(view) => matches!(
            view.as_ref(),
            ViewMessage::WorkBrowserViewportChanged(_)
                | ViewMessage::DynamicWorkBrowser(
                    _,
                    desktop_web_runtime::work_browser::Message::WorkBrowserViewportChanged(_),
                )
        ),
        #[cfg(not(target_arch = "wasm32"))]
        Message::ShijuAppPreview(event) => matches!(
            event.as_ref(),
            crate::app::shiju_apps::preview::Event::ViewportChanged { .. }
        ),
        #[cfg(not(target_arch = "wasm32"))]
        Message::TerminalGroup(_, event) => crate::app::terminal::is_resize(event),
        _ => false,
    }
}

// Let tabs, editable text, terminal surfaces and launcher tiles handle their own
// menus first. Inactive pane bodies still need a target outside the input guard.
fn pane_area<'a>(id: &str, content: Element<'a, Message>) -> RightClickArea<'a, Message> {
    let owner = id.to_owned();
    RightClickArea::new(
        content,
        Box::new(move |point| {
            message(Event::PaneMenu(Some((owner.clone(), PaneMenu::Blank(point)))))
        }),
    )
    .use_global_position()
}

pub(crate) fn single_tab_view<'a>(
    app: &'a App,
    id: &str,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    context_overlay(app, pane_area(id, content).into())
}

fn context_overlay<'a>(app: &'a App, content: Element<'a, Message>) -> Element<'a, Message> {
    #[cfg(not(target_arch = "wasm32"))]
    let content =
        iced::widget::stack![content, Element::new(super::super::shortcuts::TabKeys(app))];
    let menu = app.main_tabs.pane_menu.as_ref().and_then(|(id, menu)| match menu {
        PaneMenu::Blank(point) => Some((*point, menu_container(menu_items(app, id)))),
        PaneMenu::Title(point) => Some((*point, title_menu(app, id)?)),
        PaneMenu::SplitButton => None,
    });
    let open = menu.is_some();
    let (point, items) = menu.unwrap_or_else(|| (Point::ORIGIN, Space::new().into()));
    PointBelowOverlay::new(content, items)
        .show(open)
        .global_anchor(point)
        .within_window()
        .gap(2.0)
        .on_close(message(Event::PaneMenu(None)))
        .context_menu()
        .into()
}

fn title_menu(app: &App, id: &str) -> Option<Element<'static, Message>> {
    let group = app.navigation_tabs.active_group()?;
    let key = group.key(id)?;
    let instance = &group.panes.instance;
    Some(tab_panes::context_menu(
        app.general_settings.desktop_locale,
        message(Event::Rename(id.to_owned())),
        super::duplicate_action(app, id),
        Some(message(Event::CloseSubtab(id.to_owned()))),
        group.panes.tabs_containing(key),
        key,
        Some(&|target| {
            message(Event::PaneGrid(instance.clone(), GridAction::SwapTabs(key, target)))
        }),
        |scope| message(Event::CloseSubtabs(id.to_owned(), scope)),
        None,
    ))
}

fn surface(theme: &Theme) -> container::Style {
    container::Style { background: Some(theme.palette().background.into()), ..Default::default() }
}

fn subtab(
    app: &App,
    group: &TabGroup,
    key: u64,
    active: bool,
    max_width: f32,
) -> Option<tab_overflow::Tab<'static, Message>> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let id = group.id(key)?;
    let tab = app.navigation_tabs.open_tabs.iter().find(|tab| tab.id == id)?;
    let label = app.main_tabs.aliases.get(id).cloned().unwrap_or_else(|| {
        parse_work_resource_tab_id(id).map_or_else(
            || desktop_i18n::other::tab_label(i18n, id, &tab.title),
            |resource| title(app, resource),
        )
    });
    let width = tab_panes::tab_width(&label).min(max_width);
    let select = if app.navigation_tabs.active_tab_id.as_deref() == Some(id) {
        Message::None
    } else {
        Message::View(Box::new(ViewMessage::TabSelected(id.to_owned())))
    };
    let close = Some(message(Event::CloseSubtab(id.to_owned())));
    let owner = id.to_owned();
    let close_label = app.main_tabs.pane_menu.is_none().then(|| i18n.__("关闭标签"));
    Some(tab_overflow::Tab {
        title: label.clone(),
        width,
        active,
        select: select.clone(),
        close: close.clone(),
        context_menu: Rc::new(move |point| {
            message(Event::PaneMenu(Some((owner.clone(), PaneMenu::Title(point)))))
        }),
        view: Box::new(move || {
            tab_panes::tab(
                key,
                label.clone(),
                None,
                width,
                active,
                select.clone(),
                close.clone(),
                close_label,
            )
        }),
    })
}

fn header(
    app: &App,
    group: &TabGroup,
    pane: Pane,
    state: &TabPane,
    id: &str,
    width: f32,
) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let show_add = width >= 148.0;
    let show_maximize = width >= 184.0 && group.panes.grid.len() > 1;
    let controls = 1 + usize::from(show_add) + usize::from(show_maximize);
    let available = (width - 24.0 * controls as f32).max(0.0);
    let count = state.tabs.len().max(1);
    let max_width = if count == 1 {
        available
    } else {
        (available / count as f32)
            .max(84.0)
            .min((available - tab_overflow::OVERFLOW_WIDTH).max(54.0))
    };
    let mut tabs: Vec<_> = state
        .tabs
        .iter()
        .filter_map(|&key| subtab(app, group, key, state.active_id == Some(key), max_width))
        .collect();
    let visible =
        tab_overflow::visible_tab_count(tabs.iter().map(|tab| tab.width), available, 0.0, None);
    if visible > 0
        && let Some(active) = tabs.iter().position(|tab| tab.active)
        && active >= visible
    {
        tabs.rotate_left(active + 1 - visible);
    }
    let add = Event::NewSubtab(id.to_owned());
    let strip = tab_overflow::strip(
        tabs,
        TAB_HEADER_HEIGHT,
        0.0,
        i18n.__("更多标签页"),
        Some(message(add.clone())),
    );
    let plus = show_add.then(|| {
        tab_tooltip(app, icon_button(Icon::Plus, add, 24.0), i18n.__("新建子标签页"), None)
    });
    let split = split_menu(app, id);
    let maximize = show_maximize.then(|| {
        let (kind, label) = if group.panes.grid.maximized() == Some(pane) {
            (Icon::FullscreenExit, i18n.__("退出全屏"))
        } else {
            (Icon::Fullscreen, i18n.__("全屏"))
        };
        let toggle =
            Event::PaneGrid(group.panes.instance.clone(), GridAction::TogglePaneMaximized(pane));
        tab_tooltip(app, icon_button(kind, toggle, 24.0), label, None)
    });
    let row =
        row![strip, plus, split, maximize].align_y(Alignment::Center).height(TAB_HEADER_HEIGHT);
    container(row).width(Length::Fill).style(surface).into()
}

fn split_menu(app: &App, id: &str) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let trigger = icon_button(
        Icon::Columns,
        Event::PaneMenu(Some((id.to_owned(), PaneMenu::SplitButton))),
        24.0,
    );
    if !matches!(&app.main_tabs.pane_menu, Some((owner, PaneMenu::SplitButton)) if owner == id) {
        return tab_tooltip(app, trigger, i18n.__("分屏"), None);
    }
    PointBelowOverlay::new(trigger, menu_container(menu_items(app, id)))
        .gap(2.0)
        .show(true)
        .anchor(Point::new(0.0, 24.0))
        .within_window()
        .on_close(message(Event::PaneMenu(None)))
        .context_menu()
        .into()
}

fn menu_items(app: &App, id: &str) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let group = app.navigation_tabs.active_group();
    let item = |kind, label: &'static str, event| {
        let shortcut = match &event {
            Event::SplitMain(_, direction) => TabShortcut::Split(*direction).hint(),
            Event::CloseSubtab(_) => TabShortcut::Close.hint(),
            _ => None,
        };
        menu_item_icon_btn_with_action(
            icon(kind, 14.0).into(),
            i18n.__(label),
            shortcut,
            Some(message(event)),
            std::convert::identity,
        )
    };
    let mut items = column![
        item(Icon::Plus, "新建子标签页", Event::NewSubtab(id.to_owned())),
        menu_separator(),
    ];
    for (direction, kind, label) in SPLIT_DIRECTIONS {
        items = items.push(item(kind, label, Event::SplitMain(id.to_owned(), direction)));
    }
    items = items.push(menu_separator()).push(item(
        Icon::X,
        "关闭标签",
        Event::CloseSubtab(id.to_owned()),
    ));
    if group.is_some_and(|group| group.panes.grid.len() > 1) {
        items = items.push(item(Icon::XCircle, "关闭分屏", Event::ClosePane(id.to_owned())));
    }
    items.into()
}

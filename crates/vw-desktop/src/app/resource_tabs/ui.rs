use super::{Event, Kind, Menu, file_path, find, message, panel_tabs, title};
use crate::app::components::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, rounded_action_btn_style,
    settings_text_input_style,
};
use crate::app::{App, Message};
use desktop_assets::assets::{self, Icon};
use desktop_editor::components::preview_panel::styles::{file_icon_for, file_tab_icon_svg};
use desktop_editor::components::preview_panel::tabs::move_actions;
use desktop_editor::components::preview_panel::view::header_tabs::draggable_tab;
use desktop_navigation::components::top_bar::widgets::{
    menu_container, menu_item_btn_with_action, menu_separator,
};
use desktop_navigation::panel::tabs::TabCloseScope;
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::icons::icon_btn_style;
use desktop_ui_controls::tab_overflow;
use desktop_workspace::views::project::layout::work_resources::{
    NEW_TAB_SHORTCUT, NEW_TAB_SIZE, new_tab_button, resource_tooltip,
};
use iced::widget::{
    Space, button, column, container, hover, responsive, row, scrollable, stack, svg, text,
    text_input,
};
use iced::{Alignment, Border, Element, Length, Padding, Point, Task, Theme};
use std::rc::Rc;
use unicode_width::UnicodeWidthStr;

const TAB_MAX_WIDTH: f32 = 116.0;
const TAB_HEIGHT: f32 = NEW_TAB_SIZE;
const TAB_GAP: f32 = 4.0;
const TAB_ICON_SIZE: f32 = 13.0;
const TAB_LABEL_GAP: f32 = 6.0;
const TAB_LABEL_PADDING: f32 = 7.0;
const CLOSE_SIZE: f32 = 22.0;
const CLOSE_GUTTER: f32 = CLOSE_SIZE + 3.0;
const TAB_CHROME_WIDTH: f32 =
    TAB_ICON_SIZE + TAB_LABEL_GAP + 2.0 * TAB_LABEL_PADDING + CLOSE_GUTTER;
const TAB_MIN_WIDTH: f32 = TAB_CHROME_WIDTH + 12.0;

fn tab_width(title: &str) -> f32 {
    (TAB_CHROME_WIDTH + title.width() as f32 * 6.5).clamp(TAB_MIN_WIDTH, TAB_MAX_WIDTH)
}

fn visible_tab_widths(
    widths: &[f32],
    selected: Option<usize>,
    available: f32,
    show_new: bool,
    more_open: bool,
) -> Vec<Option<f32>> {
    let control = TAB_HEIGHT + TAB_GAP;
    let budget = available + TAB_GAP - if show_new { control } else { 0.0 };
    let total = widths.iter().map(|width| width + TAB_GAP).sum::<f32>();
    if !more_open && total <= budget {
        return widths.iter().copied().map(Some).collect();
    }

    let mut remaining = budget - control;
    let mut visible = vec![None; widths.len()];
    if let Some(index) = selected {
        let width = widths[index].min(remaining - TAB_GAP);
        if width >= TAB_MIN_WIDTH {
            visible[index] = Some(width);
            remaining -= width + TAB_GAP;
        }
    }
    for (index, &width) in widths.iter().enumerate() {
        if Some(index) != selected && width + TAB_GAP <= remaining {
            visible[index] = Some(width);
            remaining -= width + TAB_GAP;
        }
    }
    visible
}

#[cfg(test)]
mod tests;

pub(super) fn icon(kind: Icon, size: f32) -> svg::Svg<'static> {
    svg::Svg::new(assets::get_icon(kind))
        .width(size)
        .height(size)
        .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) })
}

fn icon_button(kind: Icon, action: Event, size: f32) -> Element<'static, Message> {
    button(container(icon(kind, 13.0)).center(Length::Fill))
        .on_press(message(action))
        .width(size)
        .height(size)
        .padding(0)
        .style(move |theme, status| {
            let mut style = icon_btn_style(theme, status);
            style.border.radius = (size / 2.0).into();
            style
        })
        .into()
}

pub(super) fn quiet_button_style(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    if status == button::Status::Active {
        style.background = None;
    }
    style.border = Border { radius: 6.0.into(), ..Border::default() };
    style
}

pub(crate) fn tab_icon(app: &App, id: u64) -> Icon {
    match find(app, id).map(|tab| &tab.kind) {
        Some(Kind::Browser(_) | Kind::DeferredBrowser(_)) => Icon::Globe,
        Some(Kind::Terminal(_)) => Icon::Terminal,
        Some(Kind::Usage) => Icon::BarChartFill,
        Some(Kind::Memos) => Icon::PencilSquare,
        Some(Kind::Stickies) => Icon::Sticky,
        Some(Kind::File(path)) => file_icon_for(path),
        _ => Icon::Plus,
    }
}

fn tab_tooltip(
    app: &App,
    control: impl Into<Element<'static, Message>>,
    label: impl text::IntoFragment<'static>,
    shortcut: Option<&'static str>,
) -> Element<'static, Message> {
    if app.resource_tabs.menu.is_some() {
        control.into()
    } else {
        resource_tooltip(control, label, shortcut)
    }
}

fn tab(app: &App, id: u64, title: &str, width: f32, selected: bool) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let (tab_icon, tooltip) = if let Some(path) = file_path(app, id) {
        (file_tab_icon_svg(file_icon_for(path)).width(TAB_ICON_SIZE).height(TAB_ICON_SIZE), path)
    } else {
        (icon(tab_icon(app, id), TAB_ICON_SIZE), title)
    };
    let label = row![tab_icon, SingleLineLabel::new(title.to_owned(), 12.0)]
        .spacing(TAB_LABEL_GAP)
        .align_y(Alignment::Center);
    let label = tab_tooltip(
        app,
        container(label)
            .padding(Padding::ZERO.horizontal(TAB_LABEL_PADDING))
            .center_y(Length::Fill),
        tooltip.to_owned(),
        None,
    );
    let content =
        row![label, Space::new().width(CLOSE_GUTTER)].width(Length::Fill).height(Length::Fill);
    let close = icon_button(Icon::X, Event::Close(id), CLOSE_SIZE);
    let close = container(tab_tooltip(app, close, i18n.__("关闭标签"), None))
        .padding([0, 3])
        .align_right(Length::Fill)
        .center_y(Length::Fill);
    let tab = button(hover(content, close))
        .width(width)
        .height(TAB_HEIGHT)
        .padding(0)
        .on_press(message(Event::Select(id)))
        .style(move |theme, status| {
            let mut style = quiet_button_style(theme, status);
            let tone = match status {
                button::Status::Pressed => 0.62,
                _ if selected => 0.52,
                button::Status::Hovered => 0.32,
                _ => 0.0,
            };
            style.background = (tone > 0.0)
                .then(|| theme.extended_palette().background.strong.color.scale_alpha(tone).into());
            style.border.radius = 8.0.into();
            style
        });
    RightClickArea::new(tab.into(), Box::new(move |point| message(Event::ContextMenu(id, point))))
        .use_global_position()
        .into()
}

pub(crate) fn strip(app: &App, selected: Option<u64>) -> (Element<'_, Message>, f32) {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let tabs: Vec<_> = panel_tabs(app).map(|tab| (tab.id, title(app, tab.id))).collect();
    let new_button = move || {
        tab_tooltip(
            app,
            new_tab_button(message(Event::New)),
            i18n.__("新建标签页"),
            Some(NEW_TAB_SHORTCUT),
        )
    };
    let show_new = cfg!(not(target_arch = "wasm32"));
    if tabs.is_empty() {
        return if show_new { (new_button(), TAB_HEIGHT) } else { (Space::new().into(), 0.0) };
    }
    let widths: Vec<_> = tabs.iter().map(|(_, title)| tab_width(title)).collect();
    let selected_index = tabs.iter().position(|(id, _)| Some(*id) == selected);
    let more_open = matches!(app.resource_tabs.menu, Some(Menu::More));
    let new_width = if show_new { TAB_HEIGHT + TAB_GAP } else { 0.0 };
    let one_tab_width = if selected_index.is_some() {
        TAB_MIN_WIDTH
    } else {
        widths.iter().copied().fold(TAB_MAX_WIDTH, f32::min)
    };
    let overflow_width = one_tab_width + new_width + TAB_HEIGHT + TAB_GAP;
    let all_tabs_width = widths.iter().map(|width| width + TAB_GAP).sum::<f32>() - TAB_GAP;
    let minimum_width =
        if more_open { overflow_width } else { overflow_width.min(all_tabs_width + new_width) };
    let strip = responsive(move |size| {
        let visible: Rc<[Option<f32>]> =
            visible_tab_widths(&widths, selected_index, size.width, show_new, more_open).into();
        let has_hidden = visible.iter().any(Option::is_none);
        let mut strip = row(tabs.iter().enumerate().filter_map(|(index, (id, title))| {
            let id = *id;
            let button = tab(app, id, title, visible[index]?, selected == Some(id));
            Some(draggable_tab(
                button,
                (Message::None, Message::None),
                index,
                Rc::clone(&visible),
                TAB_GAP,
                move |to| message(Event::Move { id, to }),
            ))
        }))
        .spacing(TAB_GAP)
        .align_y(Alignment::Center);
        if show_new {
            strip = strip.push(new_button());
        }
        if has_hidden || more_open {
            let more = icon_button(Icon::ChevronDown, Event::More, TAB_HEIGHT);
            let more = if more_open {
                let show_checks =
                    selected_index.is_some_and(|i| !has_hidden || visible[i].is_none());
                let items = tabs
                    .iter()
                    .zip(visible.iter())
                    .filter(|(_, width)| width.is_none() || !has_hidden)
                    .map(|((id, title), _)| {
                        let id = *id;
                        let file_icon =
                            file_path(app, id).map(|path| file_tab_icon_svg(file_icon_for(path)));
                        let option = tab_overflow::menu_item(
                            title.clone(),
                            file_icon,
                            show_checks.then_some(selected == Some(id)),
                            message(Event::Select(id)),
                            Some(message(Event::Close(id))),
                        );
                        RightClickArea::new(
                            option,
                            Box::new(move |point| message(Event::ContextMenu(id, point))),
                        )
                        .use_global_position()
                        .into()
                    });
                let menu = tab_overflow::menu(items);
                PointBelowOverlay::new(more, menu)
                    .anchor(Point::new(0.0, TAB_HEIGHT))
                    .gap(4.0)
                    .within_window()
                    .on_close(message(Event::DismissMenu))
                    .capture_keyboard()
                    .show(true)
                    .into()
            } else {
                tab_tooltip(app, more, i18n.__("更多标签页"), None)
            };
            strip = strip.push(more);
        }
        if let Some(Menu::Tab(id, point)) = app.resource_tabs.menu
            && let Some(index) = tabs.iter().position(|(tab, _)| *tab == id)
        {
            let [left, right] = move_actions(index, tabs.len(), |to| message(Event::Move { id, to }));
            let close_group = |label: &'static str, scope, enabled: bool| {
                menu_item_btn_with_action(
                    i18n.__(label),
                    None,
                    enabled.then_some(message(Event::CloseTabs(id, scope))),
                    std::convert::identity,
                )
            };
            let actions = column![
                menu_item_btn_with_action(i18n.__("左移"), None, left, std::convert::identity),
                menu_item_btn_with_action(i18n.__("右移"), None, right, std::convert::identity),
                menu_separator(),
                menu_item_btn_with_action(
                    i18n.__("关闭"),
                    None,
                    Some(message(Event::Close(id))),
                    std::convert::identity,
                ),
                menu_separator(),
                close_group(
                    "关闭左侧",
                    TabCloseScope::Left,
                    tabs.first().is_some_and(|tab| tab.0 != id)
                ),
                close_group(
                    "关闭右侧",
                    TabCloseScope::Right,
                    tabs.last().is_some_and(|tab| tab.0 != id)
                ),
                menu_separator(),
                close_group("关闭所有", TabCloseScope::All, true),
                menu_separator(),
                menu_item_btn_with_action(
                    i18n.__("移到顶部标签栏"),
                    None,
                    Some(message(Event::Promote(id))),
                    std::convert::identity,
                ),
            ];
            PointBelowOverlay::new(strip, menu_container(actions.into()))
                .global_anchor(point)
                .gap(4.0)
                .within_window()
                .on_close(message(Event::DismissMenu))
                .close_on_target_click(true)
                .capture_keyboard()
                .show(true)
                .into()
        } else {
            strip.into()
        }
    })
    .height(TAB_HEIGHT);
    (strip.into(), minimum_width)
}

fn address_id(id: u64) -> iced::widget::Id {
    iced::widget::Id::from(format!("resource-tab-address-{id}"))
}

pub(super) fn focus_address(id: u64) -> Task<Message> {
    iced::widget::operation::focus(address_id(id))
}

fn entry(kind: Icon, label: impl Into<String>, event: Option<Event>) -> Element<'static, Message> {
    button(column![icon(kind, 17.0), SingleLineLabel::new(label.into(), 13.0)].spacing(10))
        .width(Length::Fill)
        .padding([13, 14])
        .on_press_maybe(event.map(message))
        .style(|theme, status| {
            let mut style = rounded_action_btn_style(theme, status);
            style.border = Border { radius: 8.0.into(), ..Border::default() };
            if status == button::Status::Active {
                style.background =
                    Some(theme.extended_palette().background.strong.color.scale_alpha(0.38).into());
            }
            style
        })
        .into()
}

fn address_bar(
    id: u64,
    address: &str,
    placeholder: &'static str,
    submit: Option<Event>,
    clear: bool,
) -> Element<'static, Message> {
    let input = text_input(placeholder, address)
        .id(address_id(id))
        .on_input(move |value| message(Event::AddressChanged(id, value)))
        .on_submit_maybe(submit.map(message))
        .padding(Padding::from(SETTINGS_CONTROL_PADDING).left(35.0).right(35.0))
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(|theme, status| {
            let mut style = settings_text_input_style(theme, status);
            style.border.radius = 10.0.into();
            style
        });
    let address_icon = container(icon(Icon::Globe, 14.0))
        .padding(Padding::default().left(12.0))
        .center_y(Length::Fill);
    let mut bar = stack![input, address_icon];
    if clear && !address.is_empty() {
        let reset = button(icon(Icon::X, 14.0))
            .padding(5)
            .style(quiet_button_style)
            .on_press(message(Event::AddressChanged(id, String::new())));
        bar = bar.push(
            container(reset).padding([0, 6]).align_right(Length::Fill).center_y(Length::Fill),
        );
    }
    bar.into()
}

fn quick_actions(id: u64) -> impl Iterator<Item = (Icon, &'static str, Event)> {
    [
        #[cfg(not(target_arch = "wasm32"))]
        (Icon::Terminal, "终端", Event::OpenTerminal(id)),
        (Icon::BarChartFill, "用量", Event::OpenUsage(id)),
        (Icon::File, "文件", Event::OpenFile(id)),
        (Icon::PencilSquare, "备忘录", Event::OpenMemos(id)),
        (Icon::Sticky, "便签", Event::OpenStickies(id)),
    ]
    .into_iter()
}

pub(super) fn new_tab(app: &App, id: u64, address: &str) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    if super::active_promoted(app) == Some(id) {
        return main_launcher(app, id, address);
    }
    let actions = iced::widget::grid(quick_actions(id).map(|(icon, label, action)| {
        let enabled =
            !matches!(action, Event::OpenTerminal(_)) || app.navigation_tabs.project_path.is_some();
        entry(icon, i18n.__(label), enabled.then_some(action))
    }))
    .fluid(116)
    .height(Length::Shrink)
    .spacing(8);
    let submit = (!address.trim().is_empty()).then_some(Event::OpenAddress(id));
    let address = address_bar(id, address, i18n.__("输入网址"), submit, false);
    let panel = container(column![address, actions].spacing(16))
        .width(Length::Fill)
        .max_width(520)
        .padding(12);
    container(panel).center(Length::Fill).into()
}

fn launcher_menu(
    app: &App,
    id: u64,
    tiles: &[desktop_apps_ui::apps_tiles::Tile],
) -> Option<(Point, Element<'static, Message>)> {
    use desktop_apps_ui::apps_tiles::Event as Action;

    let Menu::App(owner, index, point) = app.resource_tabs.menu? else { return None };
    let tile = tiles.get(index)?;
    if owner != id || tile.more.is_empty() {
        return None;
    }
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let actions = std::iter::once(&tile.primary).chain(&tile.more);
    let items = column(actions.map(|(label, action)| {
        let enabled = !matches!(action, Action::OpenMostRecent)
            || !app.workspace_state.recent_projects.is_empty();
        menu_item_btn_with_action(
            i18n.__(*label),
            None,
            enabled.then(|| message(Event::Launch(id, action.clone()))),
            std::convert::identity,
        )
    }));
    Some((point, menu_container(items.into())))
}

fn main_launcher(app: &App, id: u64, query: &str) -> Element<'static, Message> {
    use iced::widget::grid;

    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let mut cards = Vec::new();
    let mut first = None;
    for (icon, label, action) in quick_actions(id) {
        if desktop_i18n::apps::matches_navigation(i18n, label, query) {
            first.get_or_insert_with(|| action.clone());
            cards.push(entry(icon, i18n.__(label), Some(action)));
        }
    }
    let tiles = crate::app::views::apps::launcher_tiles(app, query);
    let popup = launcher_menu(app, id, &tiles);
    for (index, tile) in tiles.into_iter().enumerate() {
        let (label, action) = tile.primary;
        let action = Event::Launch(id, action);
        first.get_or_insert_with(|| action.clone());
        let card = entry(tile.icon, tile.title, Some(action));
        if tile.more.is_empty() {
            cards.push(card);
            continue;
        }
        let card = RightClickArea::new(
            card,
            Box::new(move |point| message(Event::AppMenu(id, index, point))),
        )
        .use_global_position();
        let hint = format!("{} · {}", i18n.__(label), i18n.__("右键查看更多操作"));
        cards.push(if popup.is_none() { resource_tooltip(card, hint, None) } else { card.into() });
    }

    let submit = if query.trim().is_empty() {
        None
    } else if super::work_browser::normalize_tab_address(query).is_some() {
        Some(Event::OpenAddress(id))
    } else if cards.len() == 1 {
        first
    } else {
        None
    };
    let placeholder = if cfg!(target_arch = "wasm32") {
        i18n.__("搜索工具、网址或动作")
    } else {
        i18n.__("输入网址或搜索应用与书签")
    };
    let address = address_bar(id, query, placeholder, submit.clone(), true);
    let body: Element<'static, Message> = if cards.is_empty() {
        if let Some(action) = submit {
            entry(Icon::Globe, query.to_owned(), Some(action))
        } else {
            text(i18n.__("没有匹配项")).size(13).into()
        }
    } else {
        grid(cards).fluid(200).height(Length::Shrink).spacing(8).into()
    };
    let body = scrollable(container(body).padding([0, 7])).height(Length::Fill).direction(
        scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4)),
    );
    let panel = container(column![container(address).padding([0, 7]), body].spacing(16))
        .width(Length::Fill)
        .height(Length::Fill)
        .max_width(534)
        .max_height(480)
        .padding(12);
    let content = container(panel).center(Length::Fill);
    let open = popup.is_some();
    let (point, options) = popup.unwrap_or_else(|| (Point::ORIGIN, Space::new().into()));
    PointBelowOverlay::new(content, options)
        .show(open)
        .global_anchor(point)
        .within_window()
        .gap(4.0)
        .on_close(message(Event::DismissMenu))
        .close_on_target_click(true)
        .capture_keyboard()
        .into()
}

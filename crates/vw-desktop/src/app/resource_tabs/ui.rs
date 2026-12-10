use super::{Event, Kind, Menu, file_path, find, message, panel_tabs, title};
use crate::app::components::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, rounded_action_btn_style,
    settings_text_input_style,
};
use crate::app::{App, Message};
use desktop_assets::assets::{self, Icon};
use desktop_editor::components::preview_panel::styles::{file_icon_for, file_tab_icon_svg};
use desktop_navigation::components::top_bar::widgets::{
    menu_container, menu_item_btn_with_action, menu_item_button_style, menu_separator,
};
use desktop_navigation::panel::tabs::TabCloseScope;
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_workspace::views::project::layout::work_resources::{
    NEW_TAB_SHORTCUT, resource_tooltip,
};
use iced::widget::{
    Space, button, column, container, hover, responsive, row, scrollable, stack, svg, text,
    text_input,
};
use iced::{Alignment, Border, Element, Length, Padding, Point, Task, Theme};
use unicode_width::UnicodeWidthStr;

const TAB_MAX_WIDTH: f32 = 116.0;
const TAB_HEIGHT: f32 = 28.0;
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
    // Estimate the title's 12 px text width and leave exact ellipsis to SingleLineLabel.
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

fn icon(kind: Icon, size: f32) -> svg::Svg<'static> {
    svg::Svg::new(assets::get_icon(kind))
        .width(size)
        .height(size)
        .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) })
}

fn icon_button(
    kind: Icon,
    action: Event,
    size: f32,
    label: &'static str,
) -> Element<'static, Message> {
    let new_tab = matches!(action, Event::New);
    resource_tooltip(
        button(container(icon(kind, 13.0)).center(Length::Fill))
            .on_press(message(action))
            .width(size)
            .height(size)
            .padding(0)
            .style(move |theme, status| {
                let mut style = quiet_button_style(theme, status);
                let color = theme.extended_palette().background.strong.color;
                style.background = match status {
                    button::Status::Pressed => Some(color.scale_alpha(0.70).into()),
                    button::Status::Hovered => Some(color.scale_alpha(0.53).into()),
                    button::Status::Active if new_tab => Some(color.scale_alpha(0.32).into()),
                    _ => None,
                };
                style.border.radius = (size / 2.0).into();
                style
            }),
        label,
        new_tab.then_some(NEW_TAB_SHORTCUT),
    )
}

fn quiet_button_style(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    if status == button::Status::Active {
        style.background = None;
    }
    style.border = Border { radius: 6.0.into(), ..Border::default() };
    style
}

fn tab(app: &App, id: u64, title: &str, width: f32, selected: bool) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let (tab_icon, tooltip) = match find(app, id).map(|tab| &tab.kind) {
        Some(Kind::Browser(_)) => (icon(Icon::Globe, TAB_ICON_SIZE), title),
        Some(Kind::Terminal(_)) => (icon(Icon::Terminal, TAB_ICON_SIZE), title),
        Some(Kind::Usage) => (icon(Icon::BarChartFill, TAB_ICON_SIZE), title),
        Some(Kind::File(path)) => (
            file_tab_icon_svg(file_icon_for(path)).width(TAB_ICON_SIZE).height(TAB_ICON_SIZE),
            path.as_str(),
        ),
        _ => (icon(Icon::Plus, TAB_ICON_SIZE), title),
    };
    let label = row![tab_icon, SingleLineLabel::new(title.to_owned(), 12.0)]
        .spacing(TAB_LABEL_GAP)
        .align_y(Alignment::Center);
    let label = resource_tooltip(
        container(label)
            .padding(Padding::ZERO.horizontal(TAB_LABEL_PADDING))
            .center_y(Length::Fill),
        tooltip.to_owned(),
        None,
    );
    let content =
        row![label, Space::new().width(CLOSE_GUTTER)].width(Length::Fill).height(Length::Fill);
    let close = container(icon_button(Icon::X, Event::Close(id), CLOSE_SIZE, i18n.__("关闭标签")))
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
    let new_button = move || icon_button(Icon::Plus, Event::New, TAB_HEIGHT, i18n.__("新建标签页"));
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
        let visible = visible_tab_widths(&widths, selected_index, size.width, show_new, more_open);
        let has_hidden = visible.iter().any(Option::is_none);
        let mut strip = row(tabs.iter().zip(&visible).filter_map(|((id, title), width)| {
            width.map(|width| tab(app, *id, title, width, selected == Some(*id)))
        }))
        .spacing(TAB_GAP)
        .align_y(Alignment::Center);
        if show_new {
            strip = strip.push(new_button());
        }
        if has_hidden || more_open {
            let more =
                icon_button(Icon::ChevronDown, Event::More, TAB_HEIGHT, i18n.__("更多标签页"));
            let more = if more_open {
                let items = column(
                    tabs.iter()
                        .zip(&visible)
                        .filter(|(_, width)| width.is_none() || !has_hidden)
                        .map(|((id, title), _)| {
                            let id = *id;
                            let file_icon = file_path(app, id)
                                .map(|path| file_tab_icon_svg(file_icon_for(path)));
                            let label = row![file_icon, SingleLineLabel::new(title.clone(), 13.0)]
                                .spacing(TAB_LABEL_GAP)
                                .align_y(Alignment::Center);
                            let option = button(label)
                                .width(Length::Fill)
                                .padding([5, 8])
                                .on_press(message(Event::Select(id)))
                                .style(|theme, status| menu_item_button_style(theme, status, true));
                            RightClickArea::new(
                                option.into(),
                                Box::new(move |point| message(Event::ContextMenu(id, point))),
                            )
                            .use_global_position()
                            .into()
                        }),
                );
                let options = scrollable(container(items).padding([0, 7]))
                    .height(Length::Shrink)
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::new().width(4).scroller_width(4),
                    ));
                let menu = menu_container(container(options).max_height(260).into());
                PointBelowOverlay::new(more, menu)
                    .anchor(Point::new(0.0, TAB_HEIGHT))
                    .gap(4.0)
                    .within_window()
                    .on_close(message(Event::DismissMenu))
                    .capture_keyboard()
                    .show(true)
                    .into()
            } else {
                more
            };
            strip = strip.push(more);
        }
        if let Some(Menu::Tab(id, point)) = app.resource_tabs.menu
            && tabs.iter().any(|(tab, _)| *tab == id)
        {
            let close_group = |label: &'static str, scope, enabled: bool| {
                menu_item_btn_with_action(
                    i18n.__(label),
                    None,
                    enabled.then_some(message(Event::CloseTabs(id, scope))),
                    std::convert::identity,
                )
            };
            let actions = column![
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

fn entry(kind: Icon, label: &'static str, event: Option<Event>) -> Element<'static, Message> {
    button(column![icon(kind, 17.0), text(label).size(13)].spacing(10))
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

pub(super) fn new_tab<'a>(app: &App, id: u64, address: &'a str) -> Element<'a, Message> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let mut actions = row![].spacing(8);
    #[cfg(not(target_arch = "wasm32"))]
    {
        actions = actions.push(entry(
            Icon::Terminal,
            i18n.__("终端"),
            app.navigation_tabs.project_path.as_ref().map(|_| Event::OpenTerminal(id)),
        ));
    }
    actions = actions.push(entry(Icon::BarChartFill, i18n.__("用量"), Some(Event::OpenUsage(id))));
    actions = actions.push(entry(Icon::File, i18n.__("文件"), Some(Event::OpenFile(id))));
    let address = text_input(i18n.__("输入网址"), address)
        .id(address_id(id))
        .on_input(move |value| message(Event::AddressChanged(id, value)))
        .on_submit_maybe((!address.trim().is_empty()).then(|| message(Event::OpenAddress(id))))
        .padding(Padding::from(SETTINGS_CONTROL_PADDING).left(35.0))
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(|theme, status| {
            let mut style = settings_text_input_style(theme, status);
            style.border.radius = 10.0.into();
            style
        });
    let address_icon = container(icon(Icon::Globe, 14.0))
        .padding(Padding::default().left(12.0))
        .center_y(Length::Fill);
    let address = stack![address, address_icon];
    let panel = container(column![address, actions.width(Length::Fill)].spacing(16))
        .width(Length::Fill)
        .max_width(520)
        .padding(12);
    container(panel).center(Length::Fill).into()
}

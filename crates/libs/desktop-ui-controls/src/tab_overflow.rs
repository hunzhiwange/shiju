use std::rc::Rc;

use desktop_assets::assets::Icon;
use iced::widget::{
    Space, button, column, container, hover, mouse_area, responsive, row, scrollable, svg, text,
    tooltip,
};
use iced::{Alignment, Element, Length, Point, Theme};

use crate::overlays::BelowOverlay;
use crate::right_click_area::RightClickArea;
use crate::single_line_label::SingleLineLabel;
use crate::system_settings_common::icons::{icon_btn_style, icon_svg};
use crate::system_settings_common::select::{menu_card_style, menu_option_style};
use crate::tooltip::tooltip_dark_style;

#[cfg(test)]
#[path = "tab_overflow_tests.rs"]
mod tests;

pub const OVERFLOW_WIDTH: f32 = 30.0;

pub fn visible_tab_count(
    widths: impl IntoIterator<Item = f32>,
    available: f32,
    spacing: f32,
    reserved_width: Option<f32>,
) -> usize {
    let mut occupied = reserved_width.unwrap_or_default();
    let mut visible = 0;
    let mut visible_with_overflow = 0;
    for width in widths {
        if reserved_width.is_some() || visible > 0 {
            occupied += spacing;
        }
        occupied += width;
        if occupied > available {
            return visible_with_overflow;
        }
        visible += 1;
        if occupied + spacing + OVERFLOW_WIDTH <= available {
            visible_with_overflow = visible;
        }
    }
    visible
}

pub struct Tab<'a, Message> {
    pub width: f32,
    pub title: String,
    pub active: bool,
    pub select: Message,
    pub close: Option<Message>,
    pub context_menu: Rc<dyn Fn(Point) -> Message + 'a>,
    pub view: Box<dyn Fn() -> Element<'a, Message> + 'a>,
}

impl<'a, Message: Clone + 'a> Tab<'a, Message> {
    fn with_context_menu(&self, content: Element<'a, Message>) -> Element<'a, Message> {
        let context_menu = Rc::clone(&self.context_menu);
        RightClickArea::new(content, Box::new(move |point| context_menu(point)))
            .use_global_position()
            .into()
    }

    fn menu_item(&self, show_checks: bool) -> Element<'a, Message> {
        self.with_context_menu(menu_item(
            self.title.clone(),
            None,
            show_checks.then_some(self.active),
            self.select.clone(),
            self.close.clone(),
        ))
    }
}

/// Pass `None` for every row when the active tab is outside this menu.
pub fn menu_item<'a, Message: Clone + 'a>(
    title: String,
    icon: Option<svg::Svg<'a>>,
    check: Option<bool>,
    select: Message,
    close: Option<Message>,
) -> Element<'a, Message> {
    let mark: Option<Element<'_, Message>> = match check {
        Some(true) => Some(glyph(Icon::Check).into()),
        Some(false) => Some(Space::new().width(14).into()),
        None => None,
    };
    let label = container(
        row(mark)
            .extend(icon.map(Element::from))
            .push(SingleLineLabel::new(title, 13.0))
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([5, 6]);
    let item = if let Some(close) = close {
        let close = button(container(glyph(Icon::X)).center(Length::Fill))
            .on_press(close)
            .style(button::text)
            .padding(0)
            .width(24)
            .height(24);
        let row =
            row![label, Space::new().width(24).height(24)].align_y(Alignment::Center).spacing(2);
        hover(row, container(close).align_right(Length::Fill).center_y(Length::Fill))
    } else {
        label.into()
    };
    button(item)
        .on_press(select)
        .style(|theme, status| menu_option_style(theme, status, false))
        .width(Length::Fill)
        .padding(0)
        .into()
}

pub fn strip<'a, Message: Clone + 'a>(
    tabs: Vec<Tab<'a, Message>>,
    height: f32,
    spacing: f32,
    more_label: &'static str,
    on_blank_double_click: Option<Message>,
) -> Element<'a, Message> {
    let strip = responsive(move |size| {
        let (strip, _) = strip_row(&tabs, size.width, height, spacing, more_label);
        strip.into()
    })
    .height(height);
    // Tab buttons consume their own presses. Keep blank clicks outside the responsive row
    // so rebuilding the visible tab list preserves the first click.
    match on_blank_double_click {
        Some(message) => mouse_area(strip).on_double_click(message).into(),
        None => strip.into(),
    }
}

pub fn strip_row<'a, Message: Clone + 'a>(
    tabs: &[Tab<'a, Message>],
    width: f32,
    height: f32,
    spacing: f32,
    more_label: &'static str,
) -> (iced::widget::Row<'a, Message>, usize) {
    let count = visible_tab_count(tabs.iter().map(|tab| tab.width), width, spacing, None);
    let (visible, hidden) = tabs.split_at(count);
    let mut strip = row(visible.iter().map(|tab| tab.with_context_menu((tab.view)())))
        .align_y(Alignment::Center)
        .spacing(spacing)
        .width(Length::Fill)
        .height(height);
    if !hidden.is_empty() {
        strip = strip.push(dropdown(hidden, more_label));
    }
    (strip, count)
}

fn glyph<'a>(icon: Icon) -> svg::Svg<'a> {
    icon_svg(icon, 14.0).style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) })
}

fn dropdown<'a, Message: Clone + 'a>(
    hidden: &[Tab<'a, Message>],
    label: &'static str,
) -> Element<'a, Message> {
    let trigger = |status| {
        container(glyph(Icon::ChevronDown)).center_x(OVERFLOW_WIDTH).center_y(27).style(
            move |theme: &Theme| {
                let style = icon_btn_style(theme, status);
                container::Style {
                    background: style.background,
                    border: style.border,
                    ..Default::default()
                }
            },
        )
    };
    let trigger = tooltip(
        hover(trigger(button::Status::Active), trigger(button::Status::Hovered)),
        text(label).size(12),
        tooltip::Position::Bottom,
    )
    .gap(6)
    .padding(7)
    .style(tooltip_dark_style);
    let show_checks = hidden.iter().any(|tab| tab.active);
    let menu = menu(hidden.iter().map(|tab| tab.menu_item(show_checks)));
    BelowOverlay::new(trigger, menu)
        .toggle_on_click()
        .gap(4.0)
        .within_window()
        .align_right(true)
        .dismiss_on_escape()
        .capture_keyboard()
        .into()
}

pub fn menu<'a, Message: Clone + 'a>(
    items: impl Iterator<Item = Element<'a, Message>>,
) -> Element<'a, Message> {
    let options = column(items).spacing(2);
    container(
        scrollable(container(options).padding([0, 7]))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .height(Length::Shrink),
    )
    .padding([4, 0])
    .width(260)
    .max_height(320)
    .style(menu_card_style)
    .into()
}

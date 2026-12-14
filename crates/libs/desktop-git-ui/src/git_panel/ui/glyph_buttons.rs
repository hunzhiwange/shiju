use iced::Element;
use iced::widget::{button, text};
use iced::{Background, Border, Color, Theme};

use super::shared::{header_plain_glyph_button_style, subtle_button_style, with_tooltip};

pub(crate) fn medium_glyph_button_style(status: button::Status) -> button::Style {
    subtle_button_style(status, 8.0)
}

pub(crate) fn small_glyph_button_style(status: button::Status) -> button::Style {
    subtle_button_style(status, 6.0)
}

pub(crate) fn medium_plain_glyph_button_style(theme: &Theme) -> button::Style {
    button::Style {
        background: Some(Background::Color(Color::TRANSPARENT)),
        border: Border { radius: 8.0.into(), ..Default::default() },
        text_color: theme.extended_palette().background.strong.text,
        ..Default::default()
    }
}

pub(crate) fn small_plain_glyph_button_style(theme: &Theme) -> button::Style {
    button::Style {
        background: Some(Background::Color(Color::TRANSPARENT)),
        border: Border { radius: 6.0.into(), ..Default::default() },
        text_color: theme.extended_palette().background.strong.text,
        ..Default::default()
    }
}

#[allow(dead_code)]
pub fn medium_glyph_button<Message: Clone + 'static>(
    glyph: &'static str,
    tip: String,
    on: Message,
) -> Element<'static, Message> {
    let button = button(text(glyph).size(14))
        .on_press(on)
        .padding([4, 8])
        .style(|_theme: &Theme, status| medium_glyph_button_style(status));
    with_tooltip(button, tip, true, 6.0)
}

#[allow(dead_code)]
pub fn small_glyph_button<Message: Clone + 'static>(
    glyph: &'static str,
    tip: String,
    on: Message,
) -> Element<'static, Message> {
    let button = button(text(glyph).size(12))
        .on_press(on)
        .padding([2, 6])
        .style(|_theme: &Theme, status| small_glyph_button_style(status));
    with_tooltip(button, tip, true, 4.0)
}

#[allow(dead_code)]
pub fn medium_plain_glyph_button<Message: Clone + 'static>(
    glyph: &'static str,
    _tip: String,
    on: Message,
) -> Element<'static, Message> {
    button(text(glyph).size(14))
        .on_press(on)
        .padding([4, 8])
        .style(|theme: &Theme, _status| medium_plain_glyph_button_style(theme))
        .into()
}

#[allow(dead_code)]
pub fn small_plain_glyph_button<Message: Clone + 'static>(
    glyph: &'static str,
    _tip: String,
    on: Message,
) -> Element<'static, Message> {
    button(text(glyph).size(12))
        .on_press(on)
        .padding([1, 4])
        .style(|theme: &Theme, _status| small_plain_glyph_button_style(theme))
        .into()
}

pub fn header_plain_glyph_button<Message: Clone + 'static>(
    glyph: &'static str,
    tip: String,
    on: Message,
) -> Element<'static, Message> {
    let button = button(text(glyph).size(14))
        .on_press(on)
        .padding([4, 8])
        .style(header_plain_glyph_button_style);
    with_tooltip(button, tip, true, 6.0)
}

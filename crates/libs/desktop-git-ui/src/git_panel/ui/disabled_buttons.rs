use iced::Element;
use iced::widget::button;
use iced::{Length, Theme};

use desktop_assets::assets::Icon;

use super::shared::{disabled_button_style, disabled_icon_svg, with_tooltip};

#[allow(dead_code)]
pub fn disabled_icon_button<Message: Clone + 'static>(icon: Icon, tip: String) -> Element<'static, Message> {
    let button = button(disabled_icon_svg(icon, 18.0))
        .style(|theme: &Theme, _status| disabled_button_style(theme, 8.0));
    with_tooltip(button, tip, false, 6.0)
}

#[allow(dead_code)]
pub fn disabled_square_icon_button<Message: Clone + 'static>(icon: Icon, tip: String) -> Element<'static, Message> {
    let button = button(disabled_icon_svg(icon, 18.0))
        .padding(6)
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(32.0))
        .style(|theme: &Theme, _status| disabled_button_style(theme, 8.0));
    with_tooltip(button, tip, false, 6.0)
}

#[allow(dead_code)]
pub fn disabled_square_content_button<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
    tip: String,
) -> Element<'a, Message> {
    let button = button(content)
        .padding(6)
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(32.0))
        .style(|theme: &Theme, _status| disabled_button_style(theme, 8.0));
    with_tooltip(button, tip, false, 6.0)
}

pub fn disabled_square_content_button_tiny<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
    tip: String,
) -> Element<'a, Message> {
    let button = button(content)
        .padding(6)
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .style(|theme: &Theme, _status| disabled_button_style(theme, 7.0));
    with_tooltip(button, tip, false, 6.0)
}

#[allow(dead_code)]
pub fn disabled_square_icon_button_small<Message: Clone + 'static>(icon: Icon, tip: String) -> Element<'static, Message> {
    let button = button(disabled_icon_svg(icon, 16.0))
        .padding(6)
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(32.0))
        .style(|theme: &Theme, _status| disabled_button_style(theme, 8.0));
    with_tooltip(button, tip, false, 6.0)
}

#[allow(dead_code)]
pub fn disabled_square_icon_button_tiny<Message: Clone + 'static>(icon: Icon, tip: String) -> Element<'static, Message> {
    let button = button(disabled_icon_svg(icon, 12.0))
        .padding(6)
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .style(|theme: &Theme, _status| disabled_button_style(theme, 7.0));
    with_tooltip(button, tip, false, 6.0)
}

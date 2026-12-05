//! Git 面板通用按钮组件。
//!
//! 本模块封装 Git 面板中复用的图标、字形按钮、禁用态和提示样式。

use iced::Element;
use iced::widget::button;
use iced::{Length, Theme};

use desktop_assets::assets::Icon;

use super::shared::{
    compact_outlined_button_style, icon_svg, icon_svg_sized, outlined_button_style,
    subtle_button_style, themed_icon_svg, with_tooltip,
};

/// 构建 icon button 控件，并绑定既有消息或样式。
#[allow(dead_code)]
pub fn icon_button<Message: Clone + 'static>(icon: Icon, tip: String, on: Message) -> Element<'static, Message> {
    let button = button(icon_svg(icon))
        .on_press(on)
        .style(|theme: &Theme, status| outlined_button_style(theme, status, 8.0));
    with_tooltip(button, tip, false, 6.0)
}

/// 构建 square icon button 控件，并绑定既有消息或样式。
#[allow(dead_code)]
pub fn square_icon_button<Message: Clone + 'static>(icon: Icon, tip: String, on: Message) -> Element<'static, Message> {
    let button = button(icon_svg_sized(icon, 18.0))
        .on_press(on)
        .padding(6)
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(32.0))
        .style(|theme: &Theme, status| outlined_button_style(theme, status, 8.0));
    with_tooltip(button, tip, false, 6.0)
}

/// 构建 square icon button small 控件，并绑定既有消息或样式。
#[allow(dead_code)]
pub fn square_icon_button_small<Message: Clone + 'static>(icon: Icon, tip: String, on: Message) -> Element<'static, Message> {
    let button = button(icon_svg_sized(icon, 16.0))
        .on_press(on)
        .padding(6)
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(32.0))
        .style(|theme: &Theme, status| outlined_button_style(theme, status, 8.0));
    with_tooltip(button, tip, false, 6.0)
}

/// 构建 square icon button tiny 控件，并绑定既有消息或样式。
pub fn square_icon_button_tiny<Message: Clone + 'static>(icon: Icon, tip: String, on: Message) -> Element<'static, Message> {
    let button = button(themed_icon_svg(icon, 12.0))
        .on_press(on)
        .padding(6)
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .style(|theme: &Theme, status| compact_outlined_button_style(theme, status, 7.0));
    with_tooltip(button, tip, false, 6.0)
}

/// 构建 square icon button micro 控件，并绑定既有消息或样式。
#[allow(dead_code)]
pub fn square_icon_button_micro<Message: Clone + 'static>(icon: Icon, tip: String, on: Message) -> Element<'static, Message> {
    let button = button(themed_icon_svg(icon, 10.0))
        .on_press(on)
        .padding(4)
        .width(Length::Fixed(24.0))
        .height(Length::Fixed(24.0))
        .style(|theme: &Theme, status| compact_outlined_button_style(theme, status, 6.0));
    with_tooltip(button, tip, false, 6.0)
}

/// 构建 medium icon button 控件，并绑定既有消息或样式。
#[allow(dead_code)]
pub fn medium_icon_button<Message: Clone + 'static>(icon: Icon, tip: String, on: Message) -> Element<'static, Message> {
    let button = button(icon_svg_sized(icon, 14.0))
        .on_press(on)
        .padding(4)
        .style(|_theme: &Theme, status| subtle_button_style(status, 0.0));
    with_tooltip(button, tip, true, 6.0)
}

/// 构建 small icon button 控件，并绑定既有消息或样式。
#[allow(dead_code)]
pub fn small_icon_button<Message: Clone + 'static>(icon: Icon, tip: String, on: Message) -> Element<'static, Message> {
    let button = button(icon_svg_sized(icon, 12.0))
        .on_press(on)
        .padding(2)
        .style(|_theme: &Theme, status| subtle_button_style(status, 0.0));
    with_tooltip(button, tip, true, 4.0)
}

/// 构建 small plain icon button 控件，并绑定既有消息或样式。
pub use super::small_plain_icon_button;

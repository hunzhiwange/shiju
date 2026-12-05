//! Git 面板通用按钮组件。
//!
//! 本模块封装 Git 面板中复用的图标、字形按钮、禁用态和提示样式。

use iced::Element;
use iced::widget::button;
use iced::{Length, Theme};

use desktop_assets::assets::Icon;

use super::shared::{disabled_button_style, disabled_icon_svg, with_tooltip};

/// 构建 disabled icon button 控件，并绑定既有消息或样式。
#[allow(dead_code)]
pub fn disabled_icon_button<Message: Clone + 'static>(icon: Icon, tip: String) -> Element<'static, Message> {
    let button = button(disabled_icon_svg(icon, 18.0))
        .style(|theme: &Theme, _status| disabled_button_style(theme, 8.0));
    with_tooltip(button, tip, false, 6.0)
}

/// 构建 disabled square icon button 控件，并绑定既有消息或样式。
#[allow(dead_code)]
pub fn disabled_square_icon_button<Message: Clone + 'static>(icon: Icon, tip: String) -> Element<'static, Message> {
    let button = button(disabled_icon_svg(icon, 18.0))
        .padding(6)
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(32.0))
        .style(|theme: &Theme, _status| disabled_button_style(theme, 8.0));
    with_tooltip(button, tip, false, 6.0)
}

/// 构建 disabled square content button 控件，并绑定既有消息或样式。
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

/// 构建 disabled square content button tiny 控件，并绑定既有消息或样式。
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

/// 构建 disabled square icon button small 控件，并绑定既有消息或样式。
#[allow(dead_code)]
pub fn disabled_square_icon_button_small<Message: Clone + 'static>(icon: Icon, tip: String) -> Element<'static, Message> {
    let button = button(disabled_icon_svg(icon, 16.0))
        .padding(6)
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(32.0))
        .style(|theme: &Theme, _status| disabled_button_style(theme, 8.0));
    with_tooltip(button, tip, false, 6.0)
}

/// 构建 disabled square icon button tiny 控件，并绑定既有消息或样式。
#[allow(dead_code)]
pub fn disabled_square_icon_button_tiny<Message: Clone + 'static>(icon: Icon, tip: String) -> Element<'static, Message> {
    let button = button(disabled_icon_svg(icon, 12.0))
        .padding(6)
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .style(|theme: &Theme, _status| disabled_button_style(theme, 7.0));
    with_tooltip(button, tip, false, 6.0)
}

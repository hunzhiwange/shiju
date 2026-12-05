//! 聊天面板通用辅助函数。
//!
//! 本模块提供状态、路径、文本、主题、时间或菜单相关的小型工具，供聊天面板视图复用。

use desktop_ui_controls::text_editor_context_menu::TextContextAction;

use iced::widget::{container, text};
use iced::{Background, Border, Color, Element, Theme, Length};

pub fn copy_tooltip_content<'a, Message: Clone + 'static>(label: &'a str) -> Element<'a, Message> {
    container(text(label).size(11)).padding([4, 8]).style(copy_tooltip_style).into()
}

pub fn copy_tooltip_style(_theme: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        text_color: Some(Color::from_rgb8(0xF3, 0xF4, 0xF6)),
        background: Some(Background::Color(Color::from_rgb8(0x0B, 0x0B, 0x0B))),
        border: Border {
            width: 1.0,
            color: Color::from_rgb8(0x14, 0x14, 0x14),
            radius: 6.0.into(),
        },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.25),
            offset: iced::Vector::new(0.0, 2.0),
            blur_radius: 6.0,
        },
        ..Default::default()
    }
}

pub use desktop_chat_tools::card_style::chat_context_target_key;

pub fn chat_context_menu<'a>(
    i18n: desktop_i18n::I18n,
    is_open: bool,
) -> Option<Element<'a, TextContextAction>> {
    if !is_open {
        return None;
    }

    Some(text_context_menu(i18n, |action| action))
}

pub use crate::message_view::selection_menu::{text_context_menu, chat_context_menu_button_style, chat_context_menu_style};

pub use crate::presentation::bold_font;

pub fn capped_scroll_height(text: &str, max_height: f32) -> Length {
    const THINK_LINE_HEIGHT: f32 = 18.0;
    const THINK_VERTICAL_PADDING: f32 = 16.0;
    let lines = text.lines().count().max(1) as f32;
    let estimated = (lines * THINK_LINE_HEIGHT) + THINK_VERTICAL_PADDING;
    if estimated >= max_height { Length::Fixed(max_height) } else { Length::Shrink }
}

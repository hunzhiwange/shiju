//! 聊天面板通用辅助函数。
//!
//! 本模块提供状态、路径、文本、主题、时间或菜单相关的小型工具，供聊天面板视图复用。

use iced::widget::button;
use iced::{Background, Border, Color, Theme};

/// 根据主题与语义状态计算 muted icon color。
pub fn muted_icon_color(theme: &Theme) -> Color {
    if is_dark_theme(theme) {
        theme.palette().text.scale_alpha(0.75)
    } else {
        theme.extended_palette().secondary.base.text.scale_alpha(0.85)
    }
}

/// 根据主题与语义状态计算 mix color。
pub fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::from_rgba(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

pub use crate::presentation::icon_svg;

pub use desktop_chat_tools::card_style::chat_scroll_direction;

pub use crate::presentation::is_dark_theme;

/// 根据主题与语义状态计算 chat secondary text color。
pub use crate::presentation::chat_secondary_text_color;

/// 根据主题与语义状态计算 chat secondary muted text color。
pub use desktop_chat_tools::card_style::chat_secondary_muted_text_color;

/// 根据主题与语义状态计算 chat secondary subtle text color。
pub use crate::presentation::chat_secondary_subtle_text_color;

/// 构建 icon button style 控件，并绑定既有消息或样式。
pub fn icon_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let is_dark = is_dark_theme(theme);
    let idle_bg = if is_dark {
        Color::from_rgba8(24, 25, 29, 0.88)
    } else {
        Color::from_rgba8(247, 248, 250, 1.0)
    };
    let hover_bg = if is_dark {
        Color::from_rgba8(31, 33, 38, 0.94)
    } else {
        Color::from_rgba8(240, 243, 246, 1.0)
    };
    let pressed_bg = if is_dark {
        Color::from_rgba8(36, 38, 44, 0.98)
    } else {
        Color::from_rgba8(232, 236, 241, 1.0)
    };
    let idle_border = if is_dark {
        Color::from_rgba8(45, 48, 54, 0.9)
    } else {
        Color::from_rgba8(226, 231, 237, 1.0)
    };
    let active_border = if is_dark {
        Color::from_rgba8(63, 67, 75, 0.94)
    } else {
        Color::from_rgba8(210, 216, 224, 1.0)
    };
    let (background, border_color) = match status {
        iced::widget::button::Status::Pressed => (pressed_bg, active_border),
        iced::widget::button::Status::Hovered => (hover_bg, active_border),
        _ => (idle_bg, idle_border),
    };
    iced::widget::button::Style {
        background: Some(Background::Color(background)),
        border: Border { width: 1.0, color: border_color, radius: 999.0.into() },
        text_color: chat_secondary_text_color(theme),
        ..Default::default()
    }
}

/// 构建 eye icon button style 控件，并绑定既有消息或样式。
pub use desktop_chat_tools::card_style::eye_icon_button_style;

/// 根据主题与状态计算 eye icon svg style。
pub use desktop_chat_tools::card_style::eye_icon_svg_style;

/// 根据主题与状态计算 simplified block style。
pub use desktop_chat_tools::card_style::simplified_block_style;

/// 根据主题与状态计算 simplified code block style。
pub use desktop_chat_tools::card_style::simplified_code_block_style;

/// 构建 pill button style 控件，并绑定既有消息或样式。
pub fn pill_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let mut style = button::secondary(theme, status);
    style.border.radius = 999.0.into();
    style
}

/// 构建 file button style 控件，并绑定既有消息或样式。
pub use desktop_chat_tools::card_style::file_button_style;

/// 构建 weak file button style 控件，并绑定既有消息或样式。
pub fn weak_file_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let ext = theme.extended_palette();
    let bg = match status {
        iced::widget::button::Status::Pressed => {
            Some(ext.background.strong.color.scale_alpha(if is_dark_theme(theme) {
                0.22
            } else {
                0.16
            }))
        }
        iced::widget::button::Status::Hovered => {
            Some(ext.background.weak.color.scale_alpha(if is_dark_theme(theme) {
                0.28
            } else {
                0.35
            }))
        }
        _ => None,
    };
    iced::widget::button::Style {
        background: bg.map(Background::Color),
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 10.0.into() },
        text_color: chat_secondary_muted_text_color(theme),
        ..Default::default()
    }
}

pub use desktop_chat_tools::card_style::additions_pill;

pub use desktop_chat_tools::card_style::deletions_pill;

pub use desktop_chat_tools::card_style::change_pills;

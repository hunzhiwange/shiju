//! Git 面板通用按钮组件。
//!
//! 本模块封装 Git 面板中复用的图标、字形按钮、禁用态和提示样式。

use iced::Element;
use iced::widget::svg::{self, Svg};
use iced::widget::button;
use iced::{Background, Border, Color, Length};

use desktop_assets::assets::{Icon, get_icon};

pub(crate) fn icon_svg(icon: Icon) -> Svg<'static> {
    icon_svg_sized(icon, 18.0)
}

pub(crate) fn icon_svg_sized(icon: Icon, size: f32) -> Svg<'static> { super::icon_svg_sized(icon, size) }

pub(crate) fn disabled_icon_svg(icon: Icon, size: f32) -> Svg<'static> {
    Svg::new(get_icon(icon)).width(Length::Fixed(size)).height(Length::Fixed(size)).style(
        |theme: &iced::Theme, _status| svg::Style {
            color: Some(theme.extended_palette().background.weak.text),
        },
    )
}

pub(crate) fn themed_icon_svg(icon: Icon, size: f32) -> Svg<'static> {
    icon_svg_sized(icon, size).style(|theme: &iced::Theme, _status| svg::Style {
        color: Some(theme.extended_palette().background.strong.text),
    })
}

pub(crate) fn with_tooltip<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
    tip: String,
    compact: bool,
    gap: f32,
) -> Element<'a, Message> { super::with_tooltip(content, tip, compact, gap) }

/// 构建 outlined button style 控件，并绑定既有消息或样式。
pub(crate) fn outlined_button_style(
    theme: &iced::Theme,
    status: button::Status,
    radius: f32,
) -> button::Style {
    let palette = theme.extended_palette();
    let background = match status {
        button::Status::Hovered => Some(palette.background.weak.color.into()),
        button::Status::Pressed => Some(palette.background.strong.color.into()),
        _ => None,
    };
    button::Style {
        background,
        border: Border {
            width: 1.0,
            color: palette.background.strong.color,
            radius: radius.into(),
        },
        ..Default::default()
    }
}

/// 构建 compact outlined button style 控件，并绑定既有消息或样式。
pub(crate) fn compact_outlined_button_style(
    theme: &iced::Theme,
    status: button::Status,
    radius: f32,
) -> button::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let (background, text_color) = match status {
        button::Status::Hovered => {
            if is_dark {
                (
                    Some(Background::Color(Color::from_rgba8(0xFF, 0xFF, 0xFF, 0.12))),
                    palette.background.strong.text,
                )
            } else {
                (
                    Some(palette.background.weak.color.scale_alpha(0.5).into()),
                    palette.background.strong.text,
                )
            }
        }
        button::Status::Pressed => {
            if is_dark {
                (
                    Some(Background::Color(Color::from_rgba8(0xFF, 0xFF, 0xFF, 0.20))),
                    palette.background.strong.text,
                )
            } else {
                (
                    Some(palette.background.strong.color.scale_alpha(0.72).into()),
                    palette.background.strong.text,
                )
            }
        }
        _ => {
            if is_dark {
                (
                    Some(Background::Color(Color::from_rgba8(0xFF, 0xFF, 0xFF, 0.06))),
                    palette.background.strong.text,
                )
            } else {
                (None, palette.background.strong.text)
            }
        }
    };
    let border_color = if is_dark {
        Color::from_rgba8(0xA8, 0xB0, 0xBA, 0.28)
    } else {
        palette.background.strong.color
    };
    button::Style {
        background,
        border: Border { width: 1.0, color: border_color, radius: radius.into() },
        text_color,
        ..Default::default()
    }
}

/// 构建 disabled button style 控件，并绑定既有消息或样式。
pub(crate) fn disabled_button_style(theme: &iced::Theme, radius: f32) -> button::Style {
    let palette = theme.extended_palette();
    button::Style {
        background: Some(palette.background.weak.color.into()),
        border: Border {
            width: 1.0,
            color: palette.background.strong.color,
            radius: radius.into(),
        },
        text_color: palette.background.weak.text,
        ..Default::default()
    }
}

/// 构建 subtle button style 控件，并绑定既有消息或样式。
pub(crate) fn subtle_button_style(status: button::Status, radius: f32) -> button::Style {
    let background = match status {
        button::Status::Hovered => Color::from_rgba8(235, 235, 235, 1.0),
        button::Status::Pressed => Color::from_rgba8(225, 225, 225, 1.0),
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(Background::Color(background)),
        border: Border { radius: radius.into(), ..Default::default() },
        ..Default::default()
    }
}

/// 构建 small plain icon button style 控件，并绑定既有消息或样式。
#[cfg(test)]
pub(crate) fn small_plain_icon_button_style(
    theme: &iced::Theme,
    status: button::Status,
) -> button::Style { super::small_plain_icon_button_style(theme, status) }

/// 构建 header plain glyph button style 控件，并绑定既有消息或样式。
pub(crate) fn header_plain_glyph_button_style(
    theme: &iced::Theme,
    status: button::Status,
) -> button::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let (background, text_color) = match status {
        button::Status::Hovered => {
            if is_dark {
                (
                    Some(Background::Color(Color::from_rgba8(0xFF, 0xFF, 0xFF, 0.05))),
                    palette.background.strong.text,
                )
            } else {
                (
                    Some(Background::Color(palette.background.weak.color)),
                    palette.secondary.base.text,
                )
            }
        }
        button::Status::Pressed => {
            if is_dark {
                (
                    Some(Background::Color(Color::from_rgba8(0xFF, 0xFF, 0xFF, 0.09))),
                    palette.background.strong.text,
                )
            } else {
                (
                    Some(Background::Color(palette.background.strong.color)),
                    palette.secondary.base.text,
                )
            }
        }
        _ => (None, palette.background.strong.text),
    };
    button::Style {
        background,
        border: Border { radius: 8.0.into(), ..Default::default() },
        text_color,
        ..Default::default()
    }
}

fn is_dark_theme(theme: &iced::Theme) -> bool {
    let palette = theme.palette();
    palette.background.r + palette.background.g + palette.background.b < 1.5
}

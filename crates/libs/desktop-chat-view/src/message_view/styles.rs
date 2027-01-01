use iced::gradient;
use iced::widget::{container, row, svg, text};
use iced::{
    Alignment, Background, Border, Color, Degrees, Element, Gradient, Length, Padding, Shadow,
    Theme, Vector,
};

use super::text::Message;
use desktop_chat_tools::tool_text_support::chat_text_line_height;
use desktop_ui_controls::animated_text::neutral_sweep_text_color;
use desktop_ui_controls::glass::{
    GlassElevation, ResolvedGlassTokens, VisualQualityMode, glass_container_style,
    resolve_glass_tokens,
};
use desktop_ui_controls::status_animation::activity_spinner;

use super::super::global_status::COMPACT_ACTIVITY_TEXT_SIZE;
use crate::presentation::chat_secondary_text_color;

pub const MESSAGE_TEXT_SIZE: f32 = 15.0;
pub const MESSAGE_META_TEXT_SIZE: f32 = 13.0;
pub const PROCESSING_DURATION_TEXT_SIZE: f32 = 14.0;
pub const THINK_STATUS_TEXT_SIZE: f32 = COMPACT_ACTIVITY_TEXT_SIZE;
pub const THINK_META_TEXT_SIZE: f32 = 12.0;
#[cfg(test)]
pub use crate::message_view::layout::COMPACT_ACTION_BUTTON_RADIUS;
pub const ASSISTANT_BLOCK_SPACING: f32 = 12.0;
pub const ASSISTANT_HEADER_BODY_SPACING: f32 = 10.0;
pub const MARKDOWN_BLOCK_SPACING: f32 = 8.0;
pub const THINK_BLOCK_CONTENT_SPACING: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MessageSurfaceContract {
    pub padding: Padding,
    pub width: Length,
    pub max_width: Option<f32>,
    pub corner_radius: f32,
    pub has_background: bool,
}

pub(crate) use desktop_ui_controls::chat_skin::{ChatSkinKind, chat_skin_kind};

pub(super) fn wechat_bubble_color(sent: bool, dark: bool) -> Color {
    match (sent, dark) {
        (true, false) => Color::from_rgb8(0xb5, 0xeb, 0x7e),
        (false, false) => Color::WHITE,
        (true, true) => Color::from_rgb8(0x16, 0x65, 0x38),
        (false, true) => Color::from_rgb8(0x2c, 0x2c, 0x2c),
    }
}

pub fn message_surface_contract(is_user: bool) -> MessageSurfaceContract {
    if is_user {
        MessageSurfaceContract {
            padding: Padding { top: 8.0, right: 14.0, bottom: 8.0, left: 14.0 },
            width: Length::Fill,
            max_width: None,
            corner_radius: 16.0,
            has_background: true,
        }
    } else {
        MessageSurfaceContract {
            padding: Padding { top: 2.0, right: 2.0, bottom: 2.0, left: 0.0 },
            width: Length::Fill,
            max_width: None,
            corner_radius: 0.0,
            has_background: false,
        }
    }
}

pub fn message_surface_contract_for_theme(theme: &Theme, is_user: bool) -> MessageSurfaceContract {
    match chat_skin_kind(theme) {
        Some(ChatSkinKind::Wechat) => MessageSurfaceContract {
            padding: Padding { top: 9.0, right: 12.0, bottom: 9.0, left: 12.0 },
            width: Length::Fill,
            max_width: Some(560.0),
            corner_radius: 5.0,
            has_background: true,
        },
        Some(ChatSkinKind::Qq2009) => MessageSurfaceContract {
            padding: Padding::ZERO.left(20).top(2),
            width: Length::Fill,
            max_width: None,
            corner_radius: 0.0,
            has_background: false,
        },
        Some(ChatSkinKind::WindowsXpClassic) => MessageSurfaceContract {
            padding: Padding { top: 8.0, right: 13.0, bottom: 8.0, left: 13.0 },
            width: Length::Fill,
            max_width: None,
            corner_radius: if is_dark_theme(theme) { 3.0 } else { 0.0 },
            has_background: true,
        },
        None => message_surface_contract(is_user),
    }
}

pub(crate) fn should_show_user_bubble_specular(theme: &Theme) -> bool {
    chat_skin_kind(theme).is_none()
}

pub(crate) fn fallback_glass_tokens(theme: &Theme) -> ResolvedGlassTokens {
    resolve_glass_tokens(theme, None, VisualQualityMode::Balanced, false, false)
}

fn vertical_gradient(top: Color, bottom: Color) -> Background {
    Background::Gradient(Gradient::Linear(
        gradient::Linear::new(Degrees(180.0)).add_stop(0.0, top).add_stop(1.0, bottom),
    ))
}

fn mix_color(from: Color, to: Color, factor: f32) -> Color {
    let t = factor.clamp(0.0, 1.0);
    Color {
        r: from.r + (to.r - from.r) * t,
        g: from.g + (to.g - from.g) * t,
        b: from.b + (to.b - from.b) * t,
        a: from.a + (to.a - from.a) * t,
    }
}

pub fn user_bubble_specular_tokens(
    theme: &Theme,
    tokens: Option<&ResolvedGlassTokens>,
) -> ResolvedGlassTokens {
    if let Some(tokens) = tokens {
        return tokens.clone();
    }
    let mut resolved = fallback_glass_tokens(theme);
    resolved.specular_top = Color::WHITE.scale_alpha(if resolved.is_dark { 0.18 } else { 0.65 });
    resolved.inner_highlight = Color::WHITE.scale_alpha(if resolved.is_dark { 0.06 } else { 0.24 });
    resolved
}

pub fn glass_card_surface_style(theme: &Theme, radius: f32) -> container::Style {
    glass_card_surface_style_with_tokens(theme, radius, None)
}

pub fn glass_card_surface_style_with_tokens(
    theme: &Theme,
    radius: f32,
    tokens: Option<&ResolvedGlassTokens>,
) -> container::Style {
    let resolved = tokens.cloned().unwrap_or_else(|| fallback_glass_tokens(theme));
    glass_container_style(&resolved, GlassElevation::Card, radius)
}

pub fn glass_elevated_surface_style(theme: &Theme, radius: f32) -> container::Style {
    glass_elevated_surface_style_with_tokens(theme, radius, None)
}

pub fn glass_elevated_surface_style_with_tokens(
    theme: &Theme,
    radius: f32,
    tokens: Option<&ResolvedGlassTokens>,
) -> container::Style {
    let resolved = tokens.cloned().unwrap_or_else(|| fallback_glass_tokens(theme));
    glass_container_style(&resolved, GlassElevation::Elevated, radius)
}

pub fn message_surface_style(
    theme: &Theme,
    is_user: bool,
    is_permission_target: bool,
) -> container::Style {
    message_surface_style_with_tokens(theme, is_user, is_permission_target, None)
}

pub fn message_surface_style_with_tokens(
    theme: &Theme,
    is_user: bool,
    is_permission_target: bool,
    tokens: Option<&ResolvedGlassTokens>,
) -> container::Style {
    if !is_permission_target && let Some(skin) = chat_skin_kind(theme) {
        let is_dark = is_dark_theme(theme);
        let (top, bottom, border_color, text_color, radius, shadow) = match (skin, is_user, is_dark)
        {
            (ChatSkinKind::Wechat, _, _) => {
                let fill = wechat_bubble_color(is_user, is_dark);
                (fill, fill, fill, theme.palette().text, 5.0, Shadow::default())
            }
            (ChatSkinKind::Qq2009, _, _) => return container::Style::default(),
            // Classic dialog face for user messages and white document surface for replies.
            (ChatSkinKind::WindowsXpClassic, true, false) => (
                Color::from_rgb8(0xd4, 0xd0, 0xc8),
                Color::from_rgb8(0xd4, 0xd0, 0xc8),
                Color::from_rgb8(128, 128, 128),
                Color::BLACK,
                0.0,
                Shadow::default(),
            ),
            (ChatSkinKind::WindowsXpClassic, true, true) => (
                Color::from_rgb8(0x2b, 0x2e, 0x35),
                Color::from_rgb8(0x23, 0x26, 0x2c),
                Color::from_rgb8(0x4a, 0x50, 0x5c),
                Color::from_rgb8(0xec, 0xea, 0xe4),
                3.0,
                Shadow::default(),
            ),
            (ChatSkinKind::WindowsXpClassic, false, false) => (
                Color::WHITE,
                Color::WHITE,
                Color::from_rgb8(212, 208, 200),
                Color::BLACK,
                0.0,
                Shadow::default(),
            ),
            (ChatSkinKind::WindowsXpClassic, false, true) => (
                Color::from_rgb8(0x22, 0x25, 0x2b),
                Color::from_rgb8(0x1c, 0x1f, 0x24),
                Color::from_rgb8(0x3c, 0x41, 0x4c),
                Color::from_rgb8(0xec, 0xea, 0xe4),
                3.0,
                Shadow::default(),
            ),
        };
        return container::Style {
            text_color: Some(text_color),
            background: Some(vertical_gradient(top, bottom)),
            border: Border { width: 1.0, color: border_color, radius: radius.into() },
            shadow,
            ..Default::default()
        };
    }

    let contract = message_surface_contract(is_user);
    if !is_user {
        if is_permission_target {
            let resolved = tokens.cloned().unwrap_or_else(|| fallback_glass_tokens(theme));
            let amber = Color::from_rgb8(245, 158, 11);
            let top = mix_color(
                resolved.glass_card_top,
                amber,
                if resolved.is_dark { 0.14 } else { 0.10 },
            );
            let bottom = mix_color(
                resolved.glass_card_bottom,
                amber,
                if resolved.is_dark { 0.10 } else { 0.08 },
            );
            let border_color = if resolved.is_dark {
                Color::from_rgba8(234, 179, 8, 0.50)
            } else {
                Color::from_rgba8(217, 157, 42, 0.62)
            };
            return container::Style {
                text_color: Some(resolved.text_primary),
                background: Some(vertical_gradient(top, bottom)),
                border: Border { width: 1.0, color: border_color, radius: 14.0.into() },
                shadow: resolved.shadow_card,
                ..Default::default()
            };
        }
        return container::Style {
            background: None,
            border: Border {
                width: 0.0,
                color: Color::TRANSPARENT,
                radius: contract.corner_radius.into(),
            },
            shadow: Shadow::default(),
            ..Default::default()
        };
    }

    let resolved = tokens.cloned().unwrap_or_else(|| fallback_glass_tokens(theme));
    let reduced = resolved.quality_mode == VisualQualityMode::ReducedTransparency;
    let (top, bottom) = if reduced {
        if resolved.is_dark {
            (resolved.glass_card_top, resolved.glass_card_bottom)
        } else {
            let slate = Color::from_rgb8(15, 23, 42);
            (
                mix_color(resolved.glass_card_top, slate, 0.035),
                mix_color(resolved.glass_card_bottom, slate, 0.055),
            )
        }
    } else if resolved.is_dark {
        (Color::WHITE.scale_alpha(0.105), Color::WHITE.scale_alpha(0.068))
    } else {
        (Color::from_rgba8(244, 247, 252, 0.92), Color::from_rgba8(236, 241, 248, 0.86))
    };

    let hairline = Color {
        a: resolved.hairline.a.max(if resolved.is_dark { 0.09 } else { 0.08 }),
        ..resolved.hairline
    };
    let shadow = if resolved.is_dark {
        Shadow {
            color: Color::BLACK.scale_alpha(if reduced { 0.10 } else { 0.16 }),
            offset: Vector::new(0.0, 4.0),
            blur_radius: if reduced { 8.0 } else { 14.0 },
        }
    } else {
        Shadow {
            color: Color::from_rgb8(15, 23, 42).scale_alpha(if reduced { 0.04 } else { 0.055 }),
            offset: Vector::new(0.0, 4.0),
            blur_radius: if reduced { 8.0 } else { 14.0 },
        }
    };

    container::Style {
        text_color: Some(resolved.text_primary),
        background: Some(vertical_gradient(top, bottom)),
        border: Border { width: 1.0, color: hairline, radius: contract.corner_radius.into() },
        shadow,
        ..Default::default()
    }
}

pub fn tool_progress_dot_style(theme: &Theme) -> container::Style {
    let is_dark = is_dark_theme(theme);
    let dot_color = theme.palette().text.scale_alpha(if is_dark { 0.36 } else { 0.30 });
    let glow_color = if is_dark {
        Color::WHITE.scale_alpha(0.18)
    } else {
        theme.palette().primary.scale_alpha(0.16)
    };
    container::Style {
        background: Some(Background::Color(dot_color)),
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 999.0.into() },
        shadow: Shadow { color: glow_color, offset: Vector::ZERO, blur_radius: 6.0 },
        ..Default::default()
    }
}

pub use crate::message_view::layout::message_action_icon_color;

pub use crate::message_view::layout::message_action_button_style;

pub fn is_dark_theme(theme: &Theme) -> bool {
    theme.palette().background.r + theme.palette().background.g + theme.palette().background.b < 1.5
}

pub fn compaction_status_text_color(theme: &Theme) -> Color {
    if is_dark_theme(theme) {
        Color::from_rgb8(0xDC, 0xE3, 0xEC)
    } else {
        Color::from_rgb8(0x3D, 0x49, 0x57)
    }
}

pub fn compaction_status_card_style(theme: &Theme) -> container::Style {
    let resolved = fallback_glass_tokens(theme);
    container::Style {
        background: Some(Background::Color(resolved.glass_card_bottom)),
        border: Border { width: 1.0, color: resolved.hairline, radius: 10.0.into() },
        shadow: subtle_card_shadow(theme),
        ..Default::default()
    }
}

pub fn think_block_text_color(theme: &Theme) -> Color {
    chat_secondary_text_color(theme)
}

pub use crate::message_view::error_style::subtle_card_shadow;

pub fn thinking_status_text<'a>(
    label: &str,
    now_ms: u64,
    animation_frame: usize,
) -> Element<'a, Message> {
    let char_count = label.chars().count().max(1);
    let spinner = activity_spinner(animation_frame, THINK_STATUS_TEXT_SIZE)
        .style(|theme: &Theme, _status| svg::Style { color: Some(think_block_text_color(theme)) });
    let mut content = row![spinner].spacing(4).align_y(Alignment::Center);

    for (char_idx, character) in label.chars().enumerate() {
        content = content.push(text(character.to_string()).size(THINK_STATUS_TEXT_SIZE).style(
            move |theme: &Theme| iced::widget::text::Style {
                color: Some(neutral_sweep_text_color(
                    theme,
                    think_block_text_color(theme),
                    now_ms,
                    char_idx,
                    char_count,
                    true,
                )),
            },
        ));
    }

    content.into()
}

pub fn message_text_line_height() -> iced::widget::text::LineHeight {
    chat_text_line_height()
}

pub fn message_body_text_color(theme: &Theme, is_user: bool) -> Color {
    if is_user {
        theme.palette().text.scale_alpha(if is_dark_theme(theme) { 0.96 } else { 0.90 })
    } else {
        theme.palette().text.scale_alpha(if is_dark_theme(theme) { 0.91 } else { 0.88 })
    }
}

pub use crate::message_view::layout::message_meta_text_color;

pub fn processing_duration_text_color(theme: &Theme) -> Color {
    theme.palette().text.scale_alpha(if is_dark_theme(theme) { 0.58 } else { 0.52 })
}

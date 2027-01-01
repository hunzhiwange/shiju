use desktop_ui_controls::glass::{
    GlassElevation, ResolvedGlassTokens, VisualQualityMode, glass_container_style,
    resolve_glass_tokens,
};
use desktop_ui_controls::system_settings_common::rounded_action_btn_style;
use iced::{Background, Border, Color, Theme};

pub(crate) fn is_dark_theme(theme: &Theme) -> bool {
    theme.extended_palette().is_dark
}

fn default_glass_tokens(theme: &Theme) -> ResolvedGlassTokens {
    resolve_glass_tokens(theme, None, VisualQualityMode::Balanced, false, false)
}

pub(crate) fn panel_glass_style(tokens: &ResolvedGlassTokens) -> iced::widget::container::Style {
    glass_container_style(tokens, GlassElevation::Elevated, 22.0)
}

pub(crate) fn panel_style(theme: &Theme) -> iced::widget::container::Style {
    panel_glass_style(&default_glass_tokens(theme))
}

pub(crate) fn accent_badge_style(theme: &Theme, accent: Color) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(if is_dark_theme(theme) {
            accent.scale_alpha(0.18)
        } else {
            accent.scale_alpha(0.12)
        })),
        border: Border {
            width: 1.0,
            color: accent.scale_alpha(if is_dark_theme(theme) { 0.34 } else { 0.18 }),
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

pub(crate) fn item_glass_style(
    tokens: &ResolvedGlassTokens,
    accent: Color,
) -> iced::widget::container::Style {
    let mut style = glass_container_style(tokens, GlassElevation::Card, 16.0);
    let tint_alpha = if tokens.is_dark { 0.22 } else { 0.14 };
    let mix = if tokens.is_dark { 0.35 } else { 0.22 };
    let accent_border = accent.scale_alpha(tint_alpha);
    style.border.color = Color {
        r: tokens.hairline.r + (accent_border.r - tokens.hairline.r) * mix,
        g: tokens.hairline.g + (accent_border.g - tokens.hairline.g) * mix,
        b: tokens.hairline.b + (accent_border.b - tokens.hairline.b) * mix,
        a: tokens.hairline.a.max(if tokens.is_dark { 0.14 } else { 0.08 }),
    };
    style
}

pub(crate) fn item_style(theme: &Theme, accent: Color) -> iced::widget::container::Style {
    item_glass_style(&default_glass_tokens(theme), accent)
}

pub(crate) fn compact_action_btn_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    style.border.radius = 999.0.into();
    style
}

pub(crate) fn copy_action_btn_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    copied: bool,
) -> iced::widget::button::Style {
    let mut style = compact_action_btn_style(theme, status);
    if copied {
        let success = theme.extended_palette().success.base.color;
        style.text_color = success;
        style.border.color = success.scale_alpha(if is_dark_theme(theme) { 0.42 } else { 0.24 });
    }
    style
}

pub(crate) fn delete_action_btn_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let mut style = compact_action_btn_style(theme, status);
    let danger = if is_dark_theme(theme) {
        Color::from_rgba8(0xF5, 0xA3, 0xA3, 0.96)
    } else {
        Color::from_rgba8(0xB4, 0x23, 0x18, 0.94)
    };
    style.text_color = danger;
    style.border.color = danger.scale_alpha(if is_dark_theme(theme) { 0.32 } else { 0.18 });
    style
}

pub(crate) fn notification_copy_label(copied: bool) -> &'static str {
    if copied { "✓" } else { "复制" }
}

pub(crate) fn notification_text_editor_style(theme: &Theme) -> iced::widget::text_editor::Style {
    let value = theme.palette().text;
    iced::widget::text_editor::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 0.0.into() },
        value,
        selection: if is_dark_theme(theme) {
            Color::from_rgba8(0x8B, 0x93, 0x9C, 0.34)
        } else {
            Color::from_rgba8(0xD9, 0xDE, 0xE5, 0.92)
        },
        placeholder: value.scale_alpha(0.7),
    }
}

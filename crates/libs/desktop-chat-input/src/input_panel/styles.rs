use desktop_ui_controls::glass::{
    GlassElevation, ResolvedGlassTokens, VisualQualityMode, glass_container_style,
    resolve_glass_tokens,
};
use iced::widget::{button, container};
use iced::{Background, Border, Color, Theme};

fn is_dark_theme(theme: &Theme) -> bool {
    theme.palette().background.r + theme.palette().background.g + theme.palette().background.b < 1.5
}

pub fn square_icon_button_style(
    theme: &Theme,
    status: button::Status,
    enabled: bool,
) -> button::Style {
    let is_dark = is_dark_theme(theme);
    let text = theme.palette().text;
    button::Style {
        background: match status {
            button::Status::Hovered => Some(text.scale_alpha(0.09).into()),
            button::Status::Pressed => Some(text.scale_alpha(0.14).into()),
            _ => None,
        },
        border: Border { radius: 8.0.into(), ..Border::default() },
        text_color: if enabled {
            selector_text_color(theme, false)
        } else {
            text.scale_alpha(if is_dark { 0.36 } else { 0.42 })
        },
        ..Default::default()
    }
}

pub fn round_icon_button_style(
    theme: &Theme,
    status: button::Status,
    enabled: bool,
) -> button::Style {
    let is_dark = is_dark_theme(theme);
    let background = match status {
        button::Status::Hovered => Some(Background::Color(if is_dark {
            Color::WHITE.scale_alpha(0.085)
        } else {
            Color::from_rgba8(15, 23, 42, 0.065)
        })),
        button::Status::Pressed => Some(Background::Color(if is_dark {
            Color::WHITE.scale_alpha(0.14)
        } else {
            Color::from_rgba8(15, 23, 42, 0.11)
        })),
        _ => None,
    };

    let text_color = if !enabled {
        theme.palette().text.scale_alpha(if is_dark { 0.36 } else { 0.42 })
    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        theme.palette().text.scale_alpha(if is_dark { 0.96 } else { 0.94 })
    } else {
        theme.palette().text.scale_alpha(if is_dark { 0.88 } else { 0.84 })
    };

    button::Style {
        background,
        border: Border { radius: 999.0.into(), width: 0.0, color: Color::TRANSPARENT },
        text_color,
        shadow: iced::Shadow::default(),
        ..Default::default()
    }
}

pub fn selector_label_font() -> iced::Font {
    iced::Font { weight: iced::font::Weight::Medium, ..Default::default() }
}

pub fn selector_text_color(theme: &Theme, highlighted: bool) -> Color {
    if highlighted {
        theme.palette().text.scale_alpha(if is_dark_theme(theme) { 0.97 } else { 0.95 })
    } else {
        theme.palette().text.scale_alpha(if is_dark_theme(theme) { 0.92 } else { 0.88 })
    }
}

pub fn selector_chevron_color(theme: &Theme, highlighted: bool) -> Color {
    if highlighted {
        theme.palette().text.scale_alpha(if is_dark_theme(theme) { 0.72 } else { 0.68 })
    } else {
        theme.palette().text.scale_alpha(if is_dark_theme(theme) { 0.58 } else { 0.62 })
    }
}

pub fn selector_pill_button_style(
    theme: &Theme,
    status: button::Status,
    highlighted: bool,
) -> button::Style {
    let is_dark = is_dark_theme(theme);
    let palette = theme.palette();
    let background = match status {
        button::Status::Pressed => Some(if highlighted {
            palette.primary.scale_alpha(if is_dark { 0.24 } else { 0.18 })
        } else if is_dark {
            Color::WHITE.scale_alpha(0.13)
        } else {
            Color::from_rgba8(15, 23, 42, 0.10)
        }),
        button::Status::Hovered => Some(if highlighted {
            palette.primary.scale_alpha(if is_dark { 0.19 } else { 0.14 })
        } else if is_dark {
            Color::WHITE.scale_alpha(0.08)
        } else {
            Color::from_rgba8(15, 23, 42, 0.06)
        }),
        _ if highlighted => Some(palette.primary.scale_alpha(if is_dark { 0.14 } else { 0.10 })),
        _ => None,
    };

    button::Style {
        background: background.map(Background::Color),
        border: Border {
            radius: 999.0.into(),
            width: if highlighted { 1.0 } else { 0.0 },
            color: if highlighted {
                palette.primary.scale_alpha(if is_dark { 0.24 } else { 0.18 })
            } else {
                Color::TRANSPARENT
            },
        },
        text_color: selector_text_color(theme, highlighted),
        ..Default::default()
    }
}

pub use desktop_chat_tools::selector_style::selectable_list_button_style;

pub fn popover_glass_style(tokens: &ResolvedGlassTokens) -> container::Style {
    let radius = tokens.radius_lg.clamp(14.0, 20.0);
    glass_container_style(tokens, GlassElevation::Elevated, radius)
}

pub fn popover_style(theme: &Theme) -> container::Style {
    let tokens = resolve_glass_tokens(theme, None, VisualQualityMode::Ultra, false, false);
    glass_container_style(&tokens, GlassElevation::Elevated, 18.0)
}

pub use desktop_ui_controls::tooltip::tooltip_dark_style;

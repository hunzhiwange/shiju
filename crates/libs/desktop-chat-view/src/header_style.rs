use crate::presentation::is_dark_theme;
use desktop_ui_controls::glass::{
    ChromeDensity, GlassElevation, ResolvedGlassTokens, VisualQualityMode, glass_container_style,
    resolve_glass_tokens,
};
use desktop_ui_controls::system_settings_common::select::menu_option_style;
use iced::widget::{button, container, svg};
use iced::{Background, Border, Color, Theme};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeaderLayoutMetrics {
    pub padding_vertical: f32,
    pub padding_horizontal: f32,
    pub control_spacing: f32,
    pub icon_button_size: f32,
    pub show_primary_workspace_badge: bool,
}

pub fn header_layout_metrics(density: ChromeDensity) -> HeaderLayoutMetrics {
    match density {
        ChromeDensity::Minimal => HeaderLayoutMetrics {
            padding_vertical: 3.0,
            padding_horizontal: 10.0,
            control_spacing: 6.0,
            icon_button_size: 24.0,
            show_primary_workspace_badge: false,
        },
        ChromeDensity::Compact => HeaderLayoutMetrics {
            padding_vertical: 4.0,
            padding_horizontal: 8.0,
            control_spacing: 6.0,
            icon_button_size: 24.0,
            show_primary_workspace_badge: true,
        },
        ChromeDensity::Balanced => HeaderLayoutMetrics {
            padding_vertical: 6.0,
            padding_horizontal: 10.0,
            control_spacing: 10.0,
            icon_button_size: 26.0,
            show_primary_workspace_badge: true,
        },
    }
}

fn fallback_glass_tokens(theme: &Theme) -> ResolvedGlassTokens {
    resolve_glass_tokens(theme, None, VisualQualityMode::Balanced, false, false)
}

pub fn header_icon_color(theme: &Theme, status: svg::Status) -> Color {
    let alpha = match status {
        svg::Status::Hovered => 0.96,
        svg::Status::Idle => 0.74,
    };
    theme.palette().text.scale_alpha(alpha)
}

pub fn round_icon_button_style(
    theme: &Theme,
    status: button::Status,
    enabled: bool,
) -> button::Style {
    let is_dark = is_dark_theme(theme);
    let hover_bg = if is_dark {
        Color::WHITE.scale_alpha(0.09)
    } else {
        Color::from_rgb8(15, 23, 42).scale_alpha(0.06)
    };
    let pressed_bg = if is_dark {
        Color::WHITE.scale_alpha(0.15)
    } else {
        Color::from_rgb8(15, 23, 42).scale_alpha(0.11)
    };
    let background = match status {
        button::Status::Pressed => pressed_bg,
        button::Status::Hovered => hover_bg,
        button::Status::Active | button::Status::Disabled => Color::TRANSPARENT,
    };

    let text_color = if !enabled || matches!(status, button::Status::Disabled) {
        theme.palette().text.scale_alpha(if is_dark { 0.36 } else { 0.42 })
    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        theme.palette().text.scale_alpha(0.96)
    } else {
        theme.palette().text.scale_alpha(0.74)
    };

    button::Style {
        background: Some(Background::Color(background)),
        border: Border { radius: 999.0.into(), width: 0.0, color: Color::TRANSPARENT },
        text_color,
        shadow: iced::Shadow::default(),
        ..Default::default()
    }
}

pub fn header_surface_style(theme: &Theme, chrome: Option<Color>) -> container::Style {
    header_surface_style_with_tokens(theme, chrome, None)
}

pub fn header_surface_style_with_tokens(
    _theme: &Theme,
    chrome: Option<Color>,
    tokens: Option<&ResolvedGlassTokens>,
) -> container::Style {
    let background = chrome.map(Background::Color).or_else(|| {
        tokens.and_then(|resolved| {
            (resolved.chrome_density != ChromeDensity::Minimal)
                .then_some(Background::Color(resolved.topbar_bg))
        })
    });
    container::Style {
        background,
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 0.0.into() },
        ..Default::default()
    }
}


pub fn chat_mode_track_style(
    theme: &Theme,
    tokens: Option<&ResolvedGlassTokens>,
) -> container::Style {
    let resolved = tokens.cloned().unwrap_or_else(|| fallback_glass_tokens(theme));
    let bg = if resolved.quality_mode == VisualQualityMode::ReducedTransparency {
        resolved.sidebar_hover_pill
    } else if resolved.is_dark {
        Color::WHITE.scale_alpha(0.05)
    } else {
        Color::from_rgb8(15, 23, 42).scale_alpha(0.045)
    };
    container::Style {
        background: Some(Background::Color(bg)),
        border: Border { width: 1.0, color: resolved.hairline, radius: 999.0.into() },
        ..Default::default()
    }
}

pub fn theme_is_dark(theme: &Theme) -> bool {
    theme.palette().background.r + theme.palette().background.g + theme.palette().background.b < 1.5
}

pub fn chat_mode_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    active: bool,
) -> iced::widget::button::Style {
    let palette = theme.palette();
    let background = match status {
        button::Status::Pressed => palette.text.scale_alpha(0.16),
        button::Status::Hovered if active => palette.primary.scale_alpha(0.23),
        button::Status::Hovered => palette.text.scale_alpha(0.08),
        _ if active => palette.primary.scale_alpha(0.16),
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(Background::Color(background)),
        border: Border { radius: 999.0.into(), ..Border::default() },
        text_color: palette.text.scale_alpha(if active { 1.0 } else { 0.76 }),
        ..Default::default()
    }
}

pub fn return_to_parent_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let is_dark = theme_is_dark(theme);
    let p = theme.extended_palette();
    let (bg, border, fg) = match status {
        iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
            if is_dark {
                (
                    p.primary.base.color.scale_alpha(0.22),
                    p.primary.base.color.scale_alpha(0.40),
                    theme.palette().text.scale_alpha(0.96),
                )
            } else {
                (
                    p.primary.base.color.scale_alpha(0.14),
                    p.primary.base.color.scale_alpha(0.28),
                    p.primary.base.color.scale_alpha(0.90),
                )
            }
        }
        _ => {
            if is_dark {
                (
                    p.primary.base.color.scale_alpha(0.14),
                    p.primary.base.color.scale_alpha(0.28),
                    theme.palette().text.scale_alpha(0.92),
                )
            } else {
                (
                    p.primary.base.color.scale_alpha(0.08),
                    p.primary.base.color.scale_alpha(0.18),
                    p.primary.base.color.scale_alpha(0.82),
                )
            }
        }
    };
    iced::widget::button::Style {
        background: Some(Background::Color(bg)),
        border: Border { width: 1.0, color: border, radius: 999.0.into() },
        text_color: fg,
        ..Default::default()
    }
}

pub fn session_workspace_badge_style(theme: &Theme, is_primary: bool) -> container::Style {
    session_workspace_badge_style_with_tokens(theme, is_primary, None)
}

pub fn session_workspace_badge_style_with_tokens(
    theme: &Theme,
    is_primary: bool,
    tokens: Option<&ResolvedGlassTokens>,
) -> container::Style {
    let resolved = tokens.cloned().unwrap_or_else(|| fallback_glass_tokens(theme));
    let p = theme.extended_palette();
    let (bg, border, fg) = if is_primary {
        let bg = if resolved.quality_mode == VisualQualityMode::ReducedTransparency {
            resolved.sidebar_hover_pill
        } else if resolved.is_dark {
            Color::WHITE.scale_alpha(0.06)
        } else {
            Color::from_rgb8(15, 23, 42).scale_alpha(0.045)
        };
        (bg, resolved.hairline, resolved.text_secondary)
    } else if resolved.is_dark {
        (
            p.primary.base.color.scale_alpha(0.14),
            p.primary.base.color.scale_alpha(0.28),
            resolved.text_primary,
        )
    } else {
        (
            p.primary.base.color.scale_alpha(0.08),
            p.primary.base.color.scale_alpha(0.20),
            p.primary.base.color.scale_alpha(0.86),
        )
    };
    container::Style {
        background: Some(Background::Color(bg)),
        border: Border { width: 1.0, color: border, radius: 999.0.into() },
        text_color: Some(fg),
        ..Default::default()
    }
}

pub fn colored_text_style(color: Color) -> iced::widget::text::Style {
    iced::widget::text::Style { color: Some(color) }
}

pub fn running_status_badge_style(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color.scale_alpha(0.16))),
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 999.0.into() },
        text_color: Some(color),
        ..Default::default()
    }
}

pub fn queued_status_badge_style() -> container::Style {
    let color = Color::from_rgb8(245, 158, 11);
    container::Style {
        background: Some(Background::Color(color.scale_alpha(0.16))),
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 999.0.into() },
        text_color: Some(color),
        ..Default::default()
    }
}

pub fn session_actions_button_style(theme: &Theme, status: button::Status) -> button::Style {
    menu_option_style(theme, status, false)
}

pub fn session_actions_popover_style(theme: &Theme) -> container::Style {
    session_actions_popover_style_with_tokens(theme, None)
}

pub fn session_actions_popover_style_with_tokens(
    theme: &Theme,
    tokens: Option<&ResolvedGlassTokens>,
) -> container::Style {
    let resolved = tokens.cloned().unwrap_or_else(|| fallback_glass_tokens(theme));
    glass_container_style(&resolved, GlassElevation::Elevated, 12.0)
}

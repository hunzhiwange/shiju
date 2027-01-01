use iced::gradient;
use iced::widget::{button, container, text_editor};
use iced::{Background, Border, Color, Degrees, Gradient, Shadow, Theme, Vector};

use desktop_theme::theme_catalog::ChromeStyleOverrides;
use desktop_ui_controls::glass::{
    GlassElevation, ResolvedGlassTokens, VisualQualityMode, glass_container_style,
};

pub const BOTTOM_BAR_ICON_BUTTON_SIZE: f32 = 34.0;
pub const BOTTOM_BAR_ICON_SIZE: f32 = 17.0;
pub const BOTTOM_BAR_LARGE_ICON_SIZE: f32 = 14.0;
pub const BOTTOM_BAR_CHEVRON_ICON_SIZE: f32 = 11.0;
pub const BOTTOM_BAR_LABEL_SIZE: f32 = 12.0;

fn is_dark_theme(theme: &Theme) -> bool {
    theme.palette().background.r + theme.palette().background.g + theme.palette().background.b < 1.5
}

fn vertical_gradient(top: Color, bottom: Color) -> Background {
    Background::Gradient(Gradient::Linear(
        gradient::Linear::new(Degrees(180.0)).add_stop(0.0, top).add_stop(1.0, bottom),
    ))
}

fn lift_toward_white(color: Color, factor: f32) -> Color {
    let t = factor.clamp(0.0, 1.0);
    Color::from_rgba(
        color.r + (1.0 - color.r) * t,
        color.g + (1.0 - color.g) * t,
        color.b + (1.0 - color.b) * t,
        color.a,
    )
}

pub use super::quick_styles::*;

pub use desktop_ui_controls::tooltip::tooltip_dark_style;

pub use super::styles::square_icon_button_style;

pub use super::styles::round_icon_button_style;

pub use super::styles::selector_label_font;

pub use super::styles::selector_text_color;

pub use super::styles::selector_chevron_color;

pub use super::styles::selector_pill_button_style;

pub fn composer_selector_button_style(
    theme: &Theme,
    status: button::Status,
    highlighted: bool,
) -> button::Style {
    if highlighted {
        selector_pill_button_style(theme, status, true)
    } else {
        round_icon_button_style(theme, status, status != button::Status::Disabled)
    }
}

pub use super::styles::selectable_list_button_style;

pub use super::styles::{popover_glass_style, popover_style};

pub fn input_card_style(
    theme: &Theme,
    drop_hovered: bool,
    chrome: Option<&ChromeStyleOverrides>,
) -> container::Style {
    let is_dark = is_dark_theme(theme);
    let base_bg = input_surface(theme, chrome);
    let default_border =
        if is_dark { Color::WHITE.scale_alpha(0.11) } else { Color::from_rgba8(15, 23, 42, 0.09) };
    let chrome_border = chrome.and_then(|c| c.input_border.or(c.panel_border));
    let border_color = if drop_hovered {
        theme.palette().primary.scale_alpha(0.84)
    } else {
        chrome_border.unwrap_or(default_border)
    };
    let bottom = if drop_hovered {
        Color::from_rgba(
            base_bg.r * 0.94 + theme.palette().primary.r * 0.06,
            base_bg.g * 0.94 + theme.palette().primary.g * 0.06,
            base_bg.b * 0.94 + theme.palette().primary.b * 0.06,
            base_bg.a,
        )
    } else {
        base_bg
    };
    let top = lift_toward_white(bottom, if is_dark { 0.032 } else { 0.30 });
    let radius = chrome.and_then(|c| c.radius_px).unwrap_or(16.0);
    let shadow = if drop_hovered {
        Shadow {
            color: theme.palette().primary.scale_alpha(if is_dark { 0.24 } else { 0.14 }),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 18.0,
        }
    } else {
        Shadow {
            color: if is_dark {
                Color::BLACK.scale_alpha(0.18)
            } else {
                Color::from_rgb8(15, 23, 42).scale_alpha(0.05)
            },
            offset: Vector::new(0.0, 5.0),
            blur_radius: 16.0,
        }
    };
    container::Style {
        background: Some(vertical_gradient(top, bottom)),
        border: Border { width: 1.0, color: border_color, radius: radius.into() },
        shadow,
        ..Default::default()
    }
}

fn input_surface(theme: &Theme, chrome: Option<&ChromeStyleOverrides>) -> Color {
    chrome.and_then(|c| c.input_bg.or(c.panel_bg)).unwrap_or_else(|| {
        desktop_theme::theme_catalog::input_surface_color(
            theme,
            if is_dark_theme(theme) { 0.94 } else { 0.96 },
        )
    })
}

pub(super) const COMPOSER_RIM: f32 = 1.0;

fn composer_radius(chrome: &ChromeStyleOverrides) -> f32 {
    chrome.radius_px.unwrap_or(22.0)
}

pub(super) fn composer_inner_radius(chrome: &ChromeStyleOverrides) -> f32 {
    (composer_radius(chrome) - COMPOSER_RIM).max(0.0)
}

pub(super) fn chat_composer_style(
    theme: &Theme,
    drop_hovered: bool,
    chrome: &ChromeStyleOverrides,
) -> container::Style {
    let is_dark = is_dark_theme(theme);
    let border = chrome.input_border.or(chrome.panel_border);
    let color = if drop_hovered {
        theme.palette().primary.scale_alpha(0.86)
    } else {
        border.unwrap_or_else(|| {
            if is_dark {
                Color::WHITE.scale_alpha(0.13)
            } else {
                Color::from_rgba8(15, 23, 42, 0.10)
            }
        })
    };
    use desktop_theme::chat_skin::{ChatSkinKind, chat_skin_kind};
    let shadow = if !drop_hovered && matches!(
        chat_skin_kind(theme), Some(ChatSkinKind::Wechat | ChatSkinKind::Qq2009)
    ) {
        Shadow::default()
    } else if drop_hovered {
        Shadow {
            color: theme.palette().primary.scale_alpha(if is_dark { 0.30 } else { 0.16 }),
            offset: Vector::new(0.0, 10.0),
            blur_radius: 28.0,
        }
    } else {
        Shadow {
            color: if is_dark {
                Color::BLACK.scale_alpha(0.36)
            } else {
                Color::from_rgb8(15, 23, 42).scale_alpha(0.09)
            },
            offset: Vector::new(0.0, 10.0),
            blur_radius: 28.0,
        }
    };
    container::Style {
        border: Border { width: COMPOSER_RIM, color, radius: composer_radius(chrome).into() },
        shadow,
        ..Default::default()
    }
}

pub(super) fn composer_body_style(
    theme: &Theme,
    drop_hovered: bool,
    chrome: &ChromeStyleOverrides,
) -> container::Style {
    let input = input_card_style(theme, drop_hovered, Some(chrome));
    container::Style {
        background: input.background,
        border: Border {
            radius: iced::border::top(composer_inner_radius(chrome)),
            ..Border::default()
        },
        ..Default::default()
    }
}

pub fn composer_glass_style(
    tokens: &ResolvedGlassTokens,
    drop_hovered: bool,
    chrome: Option<&ChromeStyleOverrides>,
) -> container::Style {
    let radius = chrome.and_then(|c| c.radius_px).unwrap_or(tokens.radius_composer);
    let mut style = glass_container_style(tokens, GlassElevation::Composer, radius);
    if !drop_hovered && let Some(border) = chrome.and_then(|c| c.input_border.or(c.panel_border)) {
        style.border.color = border;
    }
    style
}

pub fn composer_context_glass_style(tokens: &ResolvedGlassTokens, radius: f32) -> container::Style {
    let base = tokens.composer_bg_bottom;
    let reduced = tokens.quality_mode == VisualQualityMode::ReducedTransparency;
    let tint = if reduced {
        if tokens.is_dark { 0.06 } else { 0.04 }
    } else if tokens.is_dark {
        0.045
    } else {
        0.028
    };
    let tone = Color::from_rgba(
        base.r + (tokens.text_primary.r - base.r) * tint,
        base.g + (tokens.text_primary.g - base.g) * tint,
        base.b + (tokens.text_primary.b - base.b) * tint,
        base.a,
    );
    container::Style {
        text_color: Some(tokens.text_secondary),
        background: Some(Background::Color(tone)),
        border: Border {
            width: 0.0,
            color: Color::TRANSPARENT,
            radius: iced::border::bottom((radius - COMPOSER_RIM).max(0.0)),
        },
        ..Default::default()
    }
}

pub(super) fn composer_drop_halo_style(theme: &Theme, radius: f32) -> container::Style {
    let is_dark = is_dark_theme(theme);
    let primary = theme.palette().primary;
    container::Style {
        background: Some(Background::Color(primary.scale_alpha(if is_dark {
            0.055
        } else {
            0.04
        }))),
        border: Border { width: 1.5, color: primary.scale_alpha(0.84), radius: radius.into() },
        shadow: Shadow {
            color: primary.scale_alpha(if is_dark { 0.30 } else { 0.16 }),
            offset: Vector::new(0.0, 10.0),
            blur_radius: 28.0,
        },
        ..Default::default()
    }
}

pub(super) fn composer_drop_specular_style(theme: &Theme, radius: f32) -> container::Style {
    let primary = theme.palette().primary;
    let edge = Color { a: 0.0, ..primary };
    let shoulder = primary.scale_alpha(0.55);
    let peak = lift_toward_white(primary, 0.38).scale_alpha(0.95);
    container::Style {
        background: Some(Background::Gradient(Gradient::Linear(
            gradient::Linear::new(Degrees(90.0))
                .add_stop(0.0, edge)
                .add_stop(0.18, shoulder)
                .add_stop(0.50, peak)
                .add_stop(0.82, shoulder)
                .add_stop(1.0, edge),
        ))),
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: iced::border::top(radius) },
        ..Default::default()
    }
}

pub fn composer_context_style(theme: &Theme, chrome: &ChromeStyleOverrides) -> container::Style {
    let base = input_surface(theme, Some(chrome));
    let text = chrome.input_text.unwrap_or_else(|| theme.palette().text);
    let tint = if is_dark_theme(theme) { 0.048 } else { 0.028 };
    let tone = Color::from_rgba(
        base.r + (text.r - base.r) * tint,
        base.g + (text.g - base.g) * tint,
        base.b + (text.b - base.b) * tint,
        base.a,
    );
    container::Style {
        background: Some(Background::Color(tone)),
        border: Border {
            radius: iced::border::bottom(composer_inner_radius(chrome)),
            ..Border::default()
        },
        ..Default::default()
    }
}

pub(super) fn manual_context_card_style(theme: &Theme, radius: f32) -> container::Style {
    let is_dark = is_dark_theme(theme);
    let primary = theme.palette().primary;
    let background = if is_dark {
        Color::from_rgba(
            primary.r * 0.20 + 18.0 / 255.0 * 0.80,
            primary.g * 0.20 + 19.0 / 255.0 * 0.80,
            primary.b * 0.20 + 22.0 / 255.0 * 0.80,
            0.96,
        )
    } else {
        Color::from_rgba(
            primary.r * 0.08 + 250.0 / 255.0 * 0.92,
            primary.g * 0.08 + 251.0 / 255.0 * 0.92,
            primary.b * 0.08 + 253.0 / 255.0 * 0.92,
            1.0,
        )
    };
    container::Style {
        background: Some(Background::Color(background)),
        border: Border { radius: iced::border::top(radius), ..Border::default() },
        ..Default::default()
    }
}

pub(super) fn manual_context_card_button_style(
    theme: &Theme,
    status: button::Status,
    radius: f32,
) -> button::Style {
    let mut style = button::Style {
        background: Some(Background::Color(Color::TRANSPARENT)),
        border: Border {
            width: 0.0,
            color: Color::TRANSPARENT,
            radius: iced::border::top_left(radius).top_right(12.0),
        },
        text_color: selector_text_color(theme, true),
        ..Default::default()
    };

    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        style.background =
            Some(Background::Color(theme.palette().primary.scale_alpha(if is_dark_theme(theme) {
                0.10
            } else {
                0.06
            })));
    }

    style
}

pub fn editor_style(
    theme: &Theme,
    status: text_editor::Status,
    requesting: bool,
    chrome: Option<&ChromeStyleOverrides>,
) -> text_editor::Style {
    let p = theme.extended_palette();
    let palette = theme.palette();
    let is_dark = is_dark_theme(theme);
    let chrome_text = chrome.and_then(|c| c.input_text);
    let value = if let Some(text) = chrome_text {
        if requesting { text.scale_alpha(0.92) } else { text }
    } else if requesting {
        palette.text.scale_alpha(0.92)
    } else {
        palette.text.scale_alpha(if is_dark { 0.96 } else { 0.94 })
    };
    let placeholder = if is_dark {
        chrome_text.unwrap_or(palette.text).scale_alpha(0.48)
    } else {
        p.secondary.base.text.scale_alpha(0.56)
    };
    let focused = matches!(status, text_editor::Status::Focused { .. });
    text_editor::Style {
        background: Background::Color(if focused {
            palette.primary.scale_alpha(if is_dark { 0.045 } else { 0.028 })
        } else {
            Color::TRANSPARENT
        }),
        border: Border {
            width: if focused { 1.0 } else { 0.0 },
            color: if focused { palette.primary.scale_alpha(0.42) } else { Color::TRANSPARENT },
            radius: 13.0.into(),
        },
        value,
        selection: theme.palette().primary.scale_alpha(if is_dark { 0.26 } else { 0.18 }),
        placeholder,
    }
}

pub fn chat_editor_style(
    theme: &Theme,
    requesting: bool,
    chrome: Option<&ChromeStyleOverrides>,
) -> text_editor::Style {
    let mut style = editor_style(theme, text_editor::Status::Active, requesting, chrome);
    style.placeholder = chrome
        .and_then(|skin| skin.input_text)
        .unwrap_or_else(|| theme.palette().text)
        .scale_alpha(0.60);
    style
}

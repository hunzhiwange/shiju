use desktop_ui_controls::glass::{ResolvedGlassTokens, VisualQualityMode, resolve_glass_tokens};
use iced::border::{Border, Radius};
use iced::widget::container::Style as ContainerStyle;
use iced::{Background, Color, Shadow, Theme};

#[cfg(test)]
use super::super::badge_styles::is_dark_theme;

#[cfg(test)]
fn blend_color(from: Color, to: Color, amount: f32) -> Color {
    let amount = amount.clamp(0.0, 1.0);
    Color {
        r: from.r + (to.r - from.r) * amount,
        g: from.g + (to.g - from.g) * amount,
        b: from.b + (to.b - from.b) * amount,
        a: from.a + (to.a - from.a) * amount,
    }
}

#[cfg(test)]
fn elevated_shadow(theme: &Theme, dark_alpha: f32, light_alpha: f32) -> Shadow {
    Shadow {
        color: Color::BLACK.scale_alpha(if is_dark_theme(theme) {
            dark_alpha
        } else {
            light_alpha
        }),
        offset: iced::Vector::new(0.0, 12.0),
        blur_radius: 28.0,
    }
}

pub fn default_glass_tokens(theme: &Theme) -> ResolvedGlassTokens {
    resolve_glass_tokens(theme, None, VisualQualityMode::Balanced, false, false)
}

fn readable_surface_color(tokens: &ResolvedGlassTokens) -> Color {
    let min_alpha =
        if tokens.quality_mode == VisualQualityMode::ReducedTransparency { 1.0 } else { 0.96 };
    Color { a: tokens.sidebar_bg.a.max(min_alpha), ..tokens.sidebar_bg }
}

pub fn work_surface_style_with_tokens(tokens: &ResolvedGlassTokens) -> ContainerStyle {
    ContainerStyle { background: Some(Background::Color(tokens.sidebar_bg)), ..Default::default() }
}

pub fn work_surface_style(theme: &Theme) -> ContainerStyle {
    work_surface_style_with_tokens(&default_glass_tokens(theme))
}

pub(crate) fn is_wechat(theme: &Theme) -> bool {
    use desktop_theme::chat_skin::{ChatSkinKind, chat_skin_kind};
    chat_skin_kind(theme) == Some(ChatSkinKind::Wechat)
}

pub fn left_rail_style(theme: &Theme) -> ContainerStyle {
    if is_wechat(theme) {
        return iced::widget::container::background(iced::color!(0x2d2d2d));
    }
    ContainerStyle {
        background: None,
        border: Border { color: Color::TRANSPARENT, width: 0.0, radius: Radius::from(0.0) },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

pub fn sidebar_hairline_style_with_tokens(tokens: &ResolvedGlassTokens) -> ContainerStyle {
    ContainerStyle { background: Some(Background::Color(tokens.hairline)), ..Default::default() }
}

pub fn sidebar_hairline_style(theme: &Theme) -> ContainerStyle {
    sidebar_hairline_style_with_tokens(&default_glass_tokens(theme))
}

pub fn session_panel_style_with_tokens(
    tokens: &ResolvedGlassTokens,
    corner_radius: f32,
) -> ContainerStyle {
    let radius = corner_radius + 4.0;
    ContainerStyle {
        text_color: Some(tokens.text_primary),
        background: Some(Background::Color(tokens.sidebar_bg)),
        border: Border { color: tokens.hairline, width: 1.0, radius: radius.into() },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

pub fn session_panel_style(theme: &Theme, corner_radius: f32) -> ContainerStyle {
    if is_wechat(theme) {
        return iced::widget::container::background(iced::color!(0x393939)).color(iced::color!(0xf1f1f1));
    }
    session_panel_style_with_tokens(&default_glass_tokens(theme), corner_radius)
}

pub fn right_column_inner_style_with_tokens(
    tokens: &ResolvedGlassTokens,
    corner_radius: f32,
) -> ContainerStyle {
    ContainerStyle {
        background: Some(Background::Color(readable_surface_color(tokens))),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: (corner_radius + 4.0).into(),
        },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

pub fn right_column_inner_style(theme: &Theme, corner_radius: f32) -> ContainerStyle {
    right_column_inner_style_with_tokens(&default_glass_tokens(theme), corner_radius)
}

pub fn work_resources_panel_style_with_tokens(tokens: &ResolvedGlassTokens) -> ContainerStyle {
    ContainerStyle {
        text_color: Some(tokens.text_primary),
        background: Some(Background::Color(readable_surface_color(tokens))),
        border: Border { color: tokens.hairline, width: 1.0, radius: tokens.radius_lg.into() },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

pub fn work_resources_panel_style(theme: &Theme) -> ContainerStyle {
    work_resources_panel_style_with_tokens(&default_glass_tokens(theme))
}

pub fn workspace_background_style_with_tokens(tokens: &ResolvedGlassTokens) -> ContainerStyle {
    ContainerStyle { background: Some(Background::Color(tokens.canvas_bg)), ..Default::default() }
}

pub fn workspace_background_style(theme: &Theme) -> ContainerStyle {
    workspace_background_style_with_tokens(&default_glass_tokens(theme))
}

#[cfg(test)]
#[path = "styles_tests.rs"]
mod styles_tests;

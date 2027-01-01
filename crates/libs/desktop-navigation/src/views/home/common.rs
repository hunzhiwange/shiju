use iced::widget::image::Handle as ImageHandle;
use iced::widget::svg::Svg;
use iced::widget::{Image, Stack, button, container, text};
use iced::{
    Background, Border, Color, ContentFit, Degrees, Element, Gradient, Length, Shadow, Theme,
    Vector, gradient,
};

use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::glass::{
    GlassElevation, ResolvedGlassTokens, VisualQualityMode, glass_container_style,
    resolve_glass_tokens, specular_rim_overlay,
};
use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style,
};

pub fn default_glass_tokens(theme: &Theme) -> ResolvedGlassTokens {
    resolve_glass_tokens(theme, None, VisualQualityMode::Balanced, false, false)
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

fn lift_card_color(base: Color, highlight: Color, factor: f32) -> Color {
    let amount = (highlight.a * factor).clamp(0.0, 0.28);
    if amount <= f32::EPSILON {
        return base;
    }
    Color {
        r: (base.r + (highlight.r - base.r) * amount).clamp(0.0, 1.0),
        g: (base.g + (highlight.g - base.g) * amount).clamp(0.0, 1.0),
        b: (base.b + (highlight.b - base.b) * amount).clamp(0.0, 1.0),
        a: base.a,
    }
}

pub fn glass_card_style(tokens: &ResolvedGlassTokens, radius: f32) -> container::Style {
    glass_container_style(tokens, GlassElevation::Card, radius)
}

pub fn glass_card_button_style(
    tokens: &ResolvedGlassTokens,
    theme: &Theme,
    status: button::Status,
    radius: f32,
    accent: Option<Color>,
    selected: bool,
) -> button::Style {
    let base = glass_container_style(tokens, GlassElevation::Card, radius);
    let hovered = matches!(status, button::Status::Hovered);
    let pressed = matches!(status, button::Status::Pressed);
    let reduced = tokens.quality_mode == VisualQualityMode::ReducedTransparency;

    let (top, bottom) = if pressed {
        (
            lift_card_color(tokens.glass_card_top, tokens.inner_highlight, 0.55),
            lift_card_color(tokens.glass_card_bottom, tokens.inner_highlight, 0.35),
        )
    } else if hovered {
        (
            lift_card_color(tokens.glass_card_top, tokens.inner_highlight, 0.38),
            lift_card_color(tokens.glass_card_bottom, tokens.inner_highlight, 0.20),
        )
    } else if selected {
        let tint = accent.unwrap_or(theme.palette().primary);
        let factor = if tokens.is_dark { 0.08 } else { 0.05 };
        (
            mix_color(tokens.glass_card_top, Color { a: tokens.glass_card_top.a, ..tint }, factor),
            tokens.glass_card_bottom,
        )
    } else {
        (tokens.glass_card_top, tokens.glass_card_bottom)
    };

    let background = if reduced {
        Some(Background::Color(top))
    } else {
        Some(Background::Gradient(Gradient::Linear(
            gradient::Linear::new(Degrees(180.0)).add_stop(0.0, top).add_stop(1.0, bottom),
        )))
    };

    let accent_color = accent.unwrap_or(theme.palette().primary);
    let border_color = if selected {
        accent_color.scale_alpha(if tokens.is_dark { 0.48 } else { 0.30 })
    } else if pressed {
        accent_color.scale_alpha(if tokens.is_dark { 0.42 } else { 0.28 })
    } else if hovered {
        if let Some(accent) = accent {
            accent.scale_alpha(if tokens.is_dark { 0.36 } else { 0.24 })
        } else {
            Color { a: (tokens.hairline.a * 1.9).clamp(0.16, 0.34), ..tokens.hairline }
        }
    } else {
        tokens.hairline
    };

    let shadow = if reduced {
        base.shadow
    } else if selected {
        Shadow {
            color: accent_color.scale_alpha(if tokens.is_dark { 0.16 } else { 0.08 }),
            offset: Vector::new(0.0, tokens.shadow_card.offset.y + 2.0),
            blur_radius: tokens.shadow_card.blur_radius + 4.0,
        }
    } else if hovered {
        Shadow {
            color: tokens.shadow_card.color.scale_alpha(1.2),
            offset: Vector::new(0.0, tokens.shadow_card.offset.y + 2.0),
            blur_radius: tokens.shadow_card.blur_radius + 4.0,
        }
    } else {
        base.shadow
    };

    button::Style {
        background,
        text_color: tokens.text_primary,
        border: Border { width: 1.0, color: border_color, radius: radius.max(0.0).into() },
        shadow,
        snap: false,
    }
}

pub fn with_card_specular<'a, M: 'a>(
    card: Element<'a, M>,
    tokens: &ResolvedGlassTokens,
    radius: f32,
) -> Element<'a, M> {
    if tokens.specular_top.a <= 0.001 {
        return card;
    }
    Stack::new().push(card).push(specular_rim_overlay(tokens, GlassElevation::Card, radius)).into()
}

pub fn is_dark_theme(theme: &Theme) -> bool {
    let palette = theme.palette();
    palette.background.r + palette.background.g + palette.background.b < 1.5
}

pub fn icon_svg(icon: Icon, size: f32) -> Svg<'static> {
    Svg::new(assets::get_icon(icon)).width(Length::Fixed(size)).height(Length::Fixed(size))
}

pub fn primary_button<'a, Message: Clone + 'a>(
    label: &'a str,
    on: Message,
) -> Element<'a, Message> {
    button(text(label).size(13).align_y(iced::alignment::Vertical::Center))
        .on_press(on)
        .height(Length::Fixed(30.0))
        .padding([0, 12])
        .style(|theme: &Theme, status| {
            let mut style = primary_action_btn_style(theme, status);
            style.border.radius = 12.0.into();
            style.shadow = iced::Shadow {
                color: theme.palette().primary.scale_alpha(0.18),
                offset: Vector::new(0.0, 10.0),
                blur_radius: 22.0,
            };
            style
        })
        .into()
}

pub fn secondary_button<'a, Message: Clone + 'a>(
    label: &'a str,
    on: Message,
) -> Element<'a, Message> {
    button(text(label).size(13).align_y(iced::alignment::Vertical::Center))
        .on_press(on)
        .height(Length::Fixed(30.0))
        .padding([0, 12])
        .style(|theme: &Theme, status| {
            let mut style = rounded_action_btn_style(theme, status);
            style.border.radius = 12.0.into();
            style
        })
        .into()
}

pub fn parse_hex_color(input: &str) -> Option<Color> {
    let hex = input.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }

    let r = u8::from_str_radix(hex.get(0..2)?, 16).ok()?;
    let g = u8::from_str_radix(hex.get(2..4)?, 16).ok()?;
    let b = u8::from_str_radix(hex.get(4..6)?, 16).ok()?;
    Some(Color::from_rgb8(r, g, b))
}

fn icon_image_handle(icon: &str) -> Option<ImageHandle> {
    let raw = icon.trim();
    if raw.is_empty() {
        return None;
    }

    let path_str =
        raw.strip_prefix("file:///").or_else(|| raw.strip_prefix("file://")).unwrap_or(raw);
    let path = std::path::Path::new(path_str);
    if path.exists() { Some(ImageHandle::from_path(path)) } else { None }
}

fn project_badge_label(title: &str) -> String {
    let mut first_non_ws = None;

    for ch in title.chars() {
        if ch.is_whitespace() {
            continue;
        }

        if first_non_ws.is_none() {
            first_non_ws = Some(ch);
        }

        if ch.is_alphanumeric() {
            return if ch.is_ascii_alphabetic() {
                ch.to_ascii_uppercase().to_string()
            } else {
                ch.to_string()
            };
        }
    }

    first_non_ws
        .map(|ch| {
            if ch.is_ascii_alphabetic() {
                ch.to_ascii_uppercase().to_string()
            } else {
                ch.to_string()
            }
        })
        .unwrap_or_else(|| "?".to_string())
}

fn stable_hash32(s: &str) -> u32 {
    let mut hash: u32 = 2166136261;
    for byte in s.as_bytes() {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(16777619);
    }
    hash
}

pub fn project_accent_color(seed: &str) -> Color {
    let palette = [
        Color::from_rgb8(0x8A, 0x3F, 0xFF),
        Color::from_rgb8(0xFF, 0x4D, 0x7D),
        Color::from_rgb8(0x00, 0xA3, 0xFF),
        Color::from_rgb8(0xF2, 0xA9, 0x00),
        Color::from_rgb8(0x2E, 0xB8, 0x72),
        Color::from_rgb8(0xFF, 0x7A, 0x00),
        Color::from_rgb8(0x00, 0xC2, 0xB8),
        Color::from_rgb8(0xEF, 0x44, 0x44),
        Color::from_rgb8(0x3B, 0x82, 0xF6),
        Color::from_rgb8(0xA8, 0x55, 0xF7),
    ];

    let index = (stable_hash32(seed) as usize) % palette.len();
    palette[index]
}

pub fn contrast_text_color(bg: Color) -> Color {
    let lum = 0.2126 * bg.r + 0.7152 * bg.g + 0.0722 * bg.b;
    if lum > 0.62 { Color::from_rgb8(18, 18, 18) } else { Color::WHITE }
}

pub fn home_emphasis_font() -> iced::Font {
    let family = if cfg!(target_os = "macos") {
        desktop_assets::fonts::ui_font_name()
    } else {
        "JetBrains Mono"
    };
    iced::Font {
        family: iced::font::Family::Name(family),
        weight: iced::font::Weight::Bold,
        ..Default::default()
    }
}

pub fn home_cjk_emphasis_font() -> iced::Font {
    iced::Font {
        family: iced::font::Family::Name(desktop_assets::fonts::ui_font_name()),
        weight: iced::font::Weight::Bold,
        ..Default::default()
    }
}

fn lighten_color(color: Color) -> Color {
    Color {
        r: (color.r + 3.0) / 4.0,
        g: (color.g + 3.0) / 4.0,
        b: (color.b + 3.0) / 4.0,
        a: color.a,
    }
}

pub fn project_avatar<'a, Message: Clone + 'a>(
    title: &str,
    path: &str,
    custom_icon: Option<&str>,
    custom_color: Option<Color>,
    size: f32,
) -> Element<'a, Message> {
    let custom_icon_trimmed = custom_icon.map(str::trim).filter(|value| !value.is_empty());
    let image_handle = custom_icon_trimmed.and_then(icon_image_handle);
    let has_image_icon = image_handle.is_some();
    let text_icon = if has_image_icon {
        None
    } else {
        custom_icon_trimmed.and_then(|value| value.chars().next().map(|ch| ch.to_string()))
    };
    let label = text_icon.unwrap_or_else(|| project_badge_label(title));
    let accent = custom_color.unwrap_or_else(|| project_accent_color(path));
    let light_bg = lighten_color(accent);
    let use_custom_bg = custom_color.is_some() && custom_icon_trimmed.is_some() && !has_image_icon;
    let badge_bg = if use_custom_bg { accent } else { light_bg };
    let badge_text = if use_custom_bg { contrast_text_color(accent) } else { accent };
    let label_size = (size * 0.36).max(16.0).min(size * 0.55).round();
    let badge_font = if label.is_ascii() { home_emphasis_font() } else { home_cjk_emphasis_font() };

    let badge_content: Element<'a, Message> =
        match image_handle {
            Some(handle) => Image::new(handle)
                .border_radius(size / 2.0)
                .content_fit(ContentFit::Fill)
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
            None => container(text(label).size(label_size).font(badge_font).style(
                move |_theme: &Theme| iced::widget::text::Style { color: Some(badge_text) },
            ))
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into(),
        };

    container(badge_content)
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .clip(has_image_icon)
        .style(move |theme: &Theme| {
            let border_color = if has_image_icon {
                accent.scale_alpha(if is_dark_theme(theme) { 0.38 } else { 0.24 })
            } else {
                lighten_color(accent)
            };

            iced::widget::container::Style {
                background: (!has_image_icon).then_some(Background::Color(badge_bg)),
                border: Border { width: 1.5, color: border_color, radius: (size / 2.0).into() },
                shadow: iced::Shadow {
                    color: Color::BLACK.scale_alpha(if has_image_icon { 0.12 } else { 0.08 }),
                    offset: Vector::new(0.0, 10.0),
                    blur_radius: 22.0,
                },
                text_color: Some(badge_text),
                ..Default::default()
            }
        })
        .into()
}
#[cfg(test)]
#[path = "common_tests.rs"]
mod common_tests;

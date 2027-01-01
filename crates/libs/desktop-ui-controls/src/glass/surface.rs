use config_ui::VisualQualityMode;
use desktop_theme::ResolvedGlassTokens;
use iced::alignment::Vertical;
use iced::border::Radius;
use iced::gradient;
use iced::widget::{Image, Space, Stack, container, image};
use iced::{
    Background, Border, Color, ContentFit, Degrees, Element, Gradient, Length, Padding, Shadow,
    Vector,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlassElevation {
    Chrome,
    Sidebar,
    #[default]
    Card,
    Composer,
    Elevated,
}

#[derive(Debug, Clone)]
pub struct GlassSurfaceConfig {
    pub elevation: GlassElevation,
    pub radius: f32,
    pub show_top_specular: bool,
    pub frosted_bg: Option<image::Handle>,
    pub rim_texture: Option<image::Handle>,
    pub padding: Padding,
}

impl Default for GlassSurfaceConfig {
    fn default() -> Self {
        Self {
            elevation: GlassElevation::Card,
            radius: 14.0,
            show_top_specular: true,
            frosted_bg: None,
            rim_texture: None,
            padding: Padding::ZERO,
        }
    }
}

impl GlassSurfaceConfig {
    pub fn for_elevation(tokens: &ResolvedGlassTokens, elevation: GlassElevation) -> Self {
        let radius = match elevation {
            GlassElevation::Chrome | GlassElevation::Sidebar => 0.0,
            GlassElevation::Card | GlassElevation::Elevated => tokens.radius_lg,
            GlassElevation::Composer => tokens.radius_composer,
        };
        Self {
            elevation,
            radius,
            show_top_specular: matches!(
                elevation,
                GlassElevation::Card | GlassElevation::Composer | GlassElevation::Elevated
            ),
            frosted_bg: None,
            rim_texture: None,
            padding: Padding::ZERO,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpecularRimStyle {
    pub enabled: bool,
    pub peak_color: Color,
    pub shoulder_color: Color,
    pub edge_color: Color,
    pub catchlight_color: Color,
    pub thickness_px: f32,
    pub radius: f32,
}

fn vertical_gradient(top: Color, bottom: Color) -> Background {
    Background::Gradient(Gradient::Linear(
        gradient::Linear::new(Degrees(180.0)).add_stop(0.0, top).add_stop(1.0, bottom),
    ))
}

fn lift_surface(base: Color, highlight: Color, strength: f32) -> Color {
    let amount = (highlight.a * strength).clamp(0.0, 0.35);
    if amount <= f32::EPSILON {
        return base;
    }
    Color {
        r: base.r + (highlight.r - base.r) * amount,
        g: base.g + (highlight.g - base.g) * amount,
        b: base.b + (highlight.b - base.b) * amount,
        a: base.a,
    }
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

pub fn glass_container_style(
    tokens: &ResolvedGlassTokens,
    elevation: GlassElevation,
    radius: f32,
) -> container::Style {
    let radius = radius.max(0.0);
    let reduced = tokens.quality_mode == VisualQualityMode::ReducedTransparency;
    let has_specular = tokens.specular_top.a > 0.001;

    let (top, bottom, border_color, shadow) = match elevation {
        GlassElevation::Chrome => {
            let lift = if reduced { 0.0 } else { 0.22 };
            let top = lift_surface(tokens.topbar_bg, tokens.inner_highlight, lift);
            (top, tokens.topbar_bg, tokens.hairline, Shadow::default())
        }
        GlassElevation::Sidebar => {
            let lift = if reduced { 0.0 } else { 0.18 };
            let top = lift_surface(tokens.sidebar_bg, tokens.inner_highlight, lift);
            (top, tokens.sidebar_bg, tokens.hairline, Shadow::default())
        }
        GlassElevation::Card => {
            (tokens.glass_card_top, tokens.glass_card_bottom, tokens.hairline, tokens.shadow_card)
        }
        GlassElevation::Composer => {
            let border = if has_specular { tokens.composer_rim_side } else { tokens.hairline };
            let shadow = Shadow {
                color: tokens.shadow_card.color,
                offset: Vector::new(tokens.shadow_card.offset.x, tokens.shadow_card.offset.y + 2.0),
                blur_radius: tokens.shadow_card.blur_radius + if reduced { 2.0 } else { 4.0 },
            };
            (tokens.composer_bg_top, tokens.composer_bg_bottom, border, shadow)
        }
        GlassElevation::Elevated => {
            let lift = if reduced { 0.06 } else { 0.30 };
            let top = lift_surface(tokens.elevated_bg, tokens.inner_highlight, lift);
            let border = if has_specular {
                mix_color(tokens.hairline, tokens.composer_rim_side, 0.45)
            } else {
                tokens.hairline
            };
            (top, tokens.elevated_bg, border, tokens.shadow_elevated)
        }
    };

    container::Style {
        text_color: Some(tokens.text_primary),
        background: Some(vertical_gradient(top, bottom)),
        border: Border { width: 1.0, color: border_color, radius: radius.into() },
        shadow,
        snap: false,
    }
}

pub fn resolve_specular_rim_style(
    tokens: &ResolvedGlassTokens,
    elevation: GlassElevation,
    radius: f32,
) -> SpecularRimStyle {
    let radius = radius.max(0.0);
    if tokens.specular_top.a <= 0.001 {
        return SpecularRimStyle {
            enabled: false,
            peak_color: Color::TRANSPARENT,
            shoulder_color: Color::TRANSPARENT,
            edge_color: Color::TRANSPARENT,
            catchlight_color: Color::TRANSPARENT,
            thickness_px: 0.0,
            radius,
        };
    }

    let reduced = tokens.quality_mode == VisualQualityMode::ReducedTransparency;
    let base_peak = match elevation {
        GlassElevation::Composer => tokens.composer_rim_top,
        GlassElevation::Elevated => tokens.specular_top.scale_alpha(0.95),
        GlassElevation::Card => tokens.specular_top.scale_alpha(0.85),
        GlassElevation::Chrome | GlassElevation::Sidebar => tokens.specular_top.scale_alpha(0.55),
    };

    let peak_alpha = if reduced {
        base_peak.a.min(if tokens.is_dark { 0.09 } else { 0.14 })
    } else {
        base_peak.a
    };
    let peak_color = Color { a: peak_alpha, ..base_peak };
    let shoulder_color = Color { a: peak_alpha * 0.52, ..base_peak };
    let edge_color = Color { a: 0.0, ..base_peak };
    let catchlight_color = if reduced || tokens.inner_highlight.a <= 0.001 {
        Color::TRANSPARENT
    } else {
        let factor = match elevation {
            GlassElevation::Composer => 0.42,
            GlassElevation::Elevated => 0.34,
            GlassElevation::Card => 0.28,
            GlassElevation::Chrome | GlassElevation::Sidebar => 0.16,
        };
        tokens.inner_highlight.scale_alpha(factor)
    };

    SpecularRimStyle {
        enabled: peak_alpha > 0.001,
        peak_color,
        shoulder_color,
        edge_color,
        catchlight_color,
        thickness_px: if peak_alpha > 0.001 { 1.0 } else { 0.0 },
        radius,
    }
}

pub fn specular_rim_overlay<'a, M: 'a>(
    tokens: &ResolvedGlassTokens,
    elevation: GlassElevation,
    radius: f32,
) -> Element<'a, M> {
    let rim = resolve_specular_rim_style(tokens, elevation, radius);
    if !rim.enabled {
        return Space::new().width(Length::Fixed(0.0)).height(Length::Fixed(0.0)).into();
    }

    let horizontal_inset = (rim.radius * 0.38).clamp(0.0, 12.0);
    let rim_gradient = Background::Gradient(Gradient::Linear(
        gradient::Linear::new(Degrees(90.0))
            .add_stop(0.0, rim.edge_color)
            .add_stop(0.16, rim.shoulder_color)
            .add_stop(0.50, rim.peak_color)
            .add_stop(0.84, rim.shoulder_color)
            .add_stop(1.0, rim.edge_color),
    ));

    let rim_line =
        container(Space::new().width(Length::Fill).height(Length::Fixed(rim.thickness_px)))
            .width(Length::Fill)
            .height(Length::Fixed(rim.thickness_px))
            .style(move |_| container::Style {
                background: Some(rim_gradient),
                border: Border {
                    width: 0.0,
                    color: Color::TRANSPARENT,
                    radius: Radius {
                        top_left: rim.radius,
                        top_right: rim.radius,
                        bottom_right: 0.0,
                        bottom_left: 0.0,
                    },
                },
                ..Default::default()
            });

    let top_line_layer = container(rim_line)
        .padding(Padding { top: 0.0, right: horizontal_inset, bottom: 0.0, left: horizontal_inset })
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Vertical::Top);

    if rim.catchlight_color.a <= 0.001 {
        return top_line_layer.into();
    }

    let catchlight_height = (rim.radius * 0.55).clamp(4.0, 12.0);
    let catchlight_gradient =
        vertical_gradient(rim.catchlight_color, Color { a: 0.0, ..rim.catchlight_color });
    let catchlight =
        container(Space::new().width(Length::Fill).height(Length::Fixed(catchlight_height)))
            .width(Length::Fill)
            .height(Length::Fixed(catchlight_height))
            .style(move |_| container::Style {
                background: Some(catchlight_gradient),
                border: Border {
                    width: 0.0,
                    color: Color::TRANSPARENT,
                    radius: Radius {
                        top_left: rim.radius,
                        top_right: rim.radius,
                        bottom_right: 0.0,
                        bottom_left: 0.0,
                    },
                },
                ..Default::default()
            });

    let catchlight_layer =
        container(catchlight).width(Length::Fill).height(Length::Fill).align_y(Vertical::Top);

    Stack::new().push(catchlight_layer).push(top_line_layer).into()
}

pub fn glass_surface<'a, M: 'a>(
    content: Element<'a, M>,
    tokens: &ResolvedGlassTokens,
    config: GlassSurfaceConfig,
) -> Element<'a, M> {
    let radius = config.radius.max(0.0);
    let style = glass_container_style(tokens, config.elevation, radius);
    let reduced = tokens.quality_mode == VisualQualityMode::ReducedTransparency;

    let frosted_bg = if reduced { None } else { config.frosted_bg };
    let rim_texture = if reduced { None } else { config.rim_texture };
    let has_specular = config.show_top_specular
        && resolve_specular_rim_style(tokens, config.elevation, radius).enabled;

    if frosted_bg.is_none() && rim_texture.is_none() {
        let base = container(content).padding(config.padding).style(move |_| style);
        if !has_specular {
            return base.into();
        }
        return Stack::new()
            .push(base)
            .push(specular_rim_overlay(tokens, config.elevation, radius))
            .into();
    }

    let text_color = style.text_color;
    let base_content = container(content)
        .padding(config.padding)
        .style(move |_| container::Style { text_color, ..Default::default() });
    let mut layered = Stack::new().push(base_content);

    if let Some(handle) = rim_texture {
        let rim_opacity = if tokens.is_dark { 0.20 } else { 0.14 };
        let rim_image = container(
            Image::new(handle)
                .content_fit(ContentFit::Cover)
                .width(Length::Fill)
                .height(Length::Fill)
                .opacity(rim_opacity)
                .border_radius(radius),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true);
        layered = layered.push_under(rim_image);
    }

    let glass_quad = container(Space::new().width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| style);
    layered = layered.push_under(glass_quad);

    if let Some(handle) = frosted_bg {
        let frosted_image = container(
            Image::new(handle)
                .content_fit(ContentFit::Cover)
                .width(Length::Fill)
                .height(Length::Fill)
                .border_radius(radius),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true);
        layered = layered.push_under(frosted_image);
    }

    if has_specular {
        layered = layered.push(specular_rim_overlay(tokens, config.elevation, radius));
    }

    layered.into()
}

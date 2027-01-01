pub mod tag_tooltip;

use crate::glass::{GlassElevation, ResolvedGlassTokens, VisualQualityMode, glass_container_style};
use crate::overlays::SideOverlay;
use desktop_i18n::I18n;
use iced::gradient;
use iced::widget::{column, container, text, tooltip};
use iced::{Background, Border, Color, Degrees, Element, Font, Gradient, Shadow, Theme, Vector};

pub fn tooltip_dark_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba8(12, 13, 15, 0.97))),
        text_color: Some(Color::WHITE),
        border: Border {
            radius: 10.0.into(),
            width: 1.0,
            color: Color::from_rgba8(255, 255, 255, 0.08),
        },
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.32),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 20.0,
        },
        ..Default::default()
    }
}

pub fn tooltip_style(theme: &Theme) -> container::Style {
    let is_dark = theme.extended_palette().is_dark;
    if is_dark {
        let base = theme.palette().background;
        let top = iced::theme::palette::mix(base, Color::WHITE, 0.07).scale_alpha(0.95);
        let bottom = base.scale_alpha(0.97);
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(
                gradient::Linear::new(Degrees(180.0)).add_stop(0.0, top).add_stop(1.0, bottom),
            ))),
            text_color: Some(theme.palette().text),
            border: Border {
                radius: 10.0.into(),
                width: 1.0,
                color: Color::WHITE.scale_alpha(0.10),
            },
            shadow: Shadow {
                color: Color::BLACK.scale_alpha(0.38),
                offset: Vector::new(0.0, 8.0),
                blur_radius: 22.0,
            },
            ..Default::default()
        }
    } else {
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(
                gradient::Linear::new(Degrees(180.0))
                    .add_stop(0.0, Color::from_rgba8(255, 255, 255, 0.98))
                    .add_stop(1.0, Color::from_rgba8(246, 248, 253, 0.95)),
            ))),
            text_color: Some(theme.palette().text),
            border: Border {
                radius: 10.0.into(),
                width: 1.0,
                color: Color::from_rgba8(15, 23, 42, 0.09),
            },
            shadow: Shadow {
                color: Color::from_rgb8(15, 23, 42).scale_alpha(0.12),
                offset: Vector::new(0.0, 8.0),
                blur_radius: 20.0,
            },
            ..Default::default()
        }
    }
}

pub fn tooltip_glass_style(tokens: &ResolvedGlassTokens) -> container::Style {
    let radius = tokens.radius_md.clamp(8.0, 14.0);
    let mut style = glass_container_style(tokens, GlassElevation::Elevated, radius);
    let reduced = tokens.quality_mode == VisualQualityMode::ReducedTransparency;
    style.shadow = Shadow {
        color: tokens.shadow_elevated.color,
        offset: Vector::new(0.0, 8.0),
        blur_radius: if reduced { 12.0 } else { 22.0 },
    };
    style
}

#[derive(Clone, Copy)]
pub struct ModelCapabilities {
    pub toolcall: bool,
    pub attachment: bool,
    pub context_limit: u64,
}

pub fn model_tooltip<'a, Message: Clone + 'a>(
    control: impl Into<Element<'a, Message>>,
    i18n: I18n,
    model_name: String,
    provider: String,
    capabilities: ModelCapabilities,
) -> Element<'a, Message> {
    let details =
        model_tooltip_content(i18n, model_name, provider, capabilities, tooltip_dark_style);
    SideOverlay::new(control, details).hover_only().gap(8.0).into()
}

pub fn model_tooltip_content<'a, Message: 'a>(
    i18n: I18n,
    model_name: String,
    provider: String,
    capabilities: ModelCapabilities,
    style: fn(&Theme) -> container::Style,
) -> container::Container<'a, Message> {
    let metadata = desktop_i18n::__!(
        i18n,
        "工具 %s · 图片输入 %s · 上下文限制 %u",
        if capabilities.toolcall { "✓" } else { "✕" },
        if capabilities.attachment { "✓" } else { "✕" },
        capabilities.context_limit
    )
    .expect("valid model capabilities template");
    container(
        column![
            text(model_name).size(12).wrapping(text::Wrapping::WordOrGlyph).color(Color::WHITE),
            text(provider)
                .size(11)
                .wrapping(text::Wrapping::WordOrGlyph)
                .color(Color::WHITE.scale_alpha(0.72)),
            text(metadata)
                .size(11)
                .wrapping(text::Wrapping::WordOrGlyph)
                .color(Color::from_rgb8(255, 225, 80)),
        ]
        .spacing(2),
    )
    .style(style)
    .padding([6, 8])
    .width(240)
}

pub fn project_tooltip<'a, Message: 'a>(
    control: impl Into<Element<'a, Message>>,
    name: impl text::IntoFragment<'a>,
    path: &'a str,
    position: tooltip::Position,
) -> Element<'a, Message> {
    project_tooltip_with_max_width(control, name, path, position, 360.0)
}

pub fn project_tooltip_with_max_width<'a, Message: 'a>(
    control: impl Into<Element<'a, Message>>,
    name: impl text::IntoFragment<'a>,
    path: &'a str,
    position: tooltip::Position,
    max_width: f32,
) -> Element<'a, Message> {
    let name = text(name)
        .size(13)
        .font(Font { weight: iced::font::Weight::Bold, ..Font::DEFAULT })
        .shaping(text::Shaping::Advanced)
        .wrapping(text::Wrapping::WordOrGlyph);
    let path = text(path)
        .size(12)
        .color(Color::from_rgb8(197, 198, 202))
        .shaping(text::Shaping::Advanced)
        .wrapping(text::Wrapping::WordOrGlyph);
    let details = container(column![name, path].spacing(4)).max_width(max_width);

    tooltip(control, details, position).gap(8).padding(10).style(tooltip_dark_style).into()
}

pub fn project_tooltip_with_glass<'a, Message: 'a>(
    control: impl Into<Element<'a, Message>>,
    name: impl text::IntoFragment<'a>,
    path: &'a str,
    position: tooltip::Position,
    tokens: &ResolvedGlassTokens,
) -> Element<'a, Message> {
    let style = tooltip_glass_style(tokens);
    let name = text(name)
        .size(13)
        .color(tokens.text_primary)
        .font(Font { weight: iced::font::Weight::Bold, ..Font::DEFAULT })
        .shaping(text::Shaping::Advanced)
        .wrapping(text::Wrapping::WordOrGlyph);
    let path = text(path)
        .size(12)
        .color(tokens.text_muted)
        .shaping(text::Shaping::Advanced)
        .wrapping(text::Wrapping::WordOrGlyph);
    let details = container(column![name, path].spacing(4)).max_width(360.0);

    tooltip(control, details, position).gap(8).padding(10).style(move |_| style).into()
}

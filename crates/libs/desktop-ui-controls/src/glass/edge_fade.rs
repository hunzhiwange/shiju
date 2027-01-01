use iced::gradient;
use iced::widget::{Column, Space, Stack, container};
use iced::{Background, Color, Degrees, Element, Gradient, Length};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FadeEdge {
    Top,
    Bottom,
    Left,
    Right,
}

fn fade_angle(edge: FadeEdge) -> Degrees {
    match edge {
        FadeEdge::Top => Degrees(180.0),
        FadeEdge::Bottom => Degrees(0.0),
        FadeEdge::Left => Degrees(90.0),
        FadeEdge::Right => Degrees(270.0),
    }
}

pub fn edge_fade_style(edge: FadeEdge, base_color: Color) -> container::Style {
    let mid_near = Color { a: base_color.a * 0.72, ..base_color };
    let mid_far = Color { a: base_color.a * 0.24, ..base_color };
    let transparent = Color { a: 0.0, ..base_color };

    let fill = Background::Gradient(Gradient::Linear(
        gradient::Linear::new(fade_angle(edge))
            .add_stop(0.0, base_color)
            .add_stop(0.38, mid_near)
            .add_stop(0.72, mid_far)
            .add_stop(1.0, transparent),
    ));

    container::Style { background: Some(fill), ..Default::default() }
}

pub fn edge_fade_strip<'a, M: 'a>(
    edge: FadeEdge,
    base_color: Color,
    extent_px: f32,
) -> Element<'a, M> {
    if !extent_px.is_finite() || extent_px <= 0.0 || base_color.a <= 0.001 {
        return Space::new().width(Length::Fixed(0.0)).height(Length::Fixed(0.0)).into();
    }

    let style = edge_fade_style(edge, base_color);
    let (width, height) = match edge {
        FadeEdge::Top | FadeEdge::Bottom => (Length::Fill, Length::Fixed(extent_px)),
        FadeEdge::Left | FadeEdge::Right => (Length::Fixed(extent_px), Length::Fill),
    };

    container(Space::new().width(Length::Fill).height(Length::Fill))
        .width(width)
        .height(height)
        .style(move |_| style)
        .into()
}

pub fn with_vertical_edge_fade<'a, M: 'a>(
    content: Element<'a, M>,
    base_color: Color,
    top_extent_px: f32,
    bottom_extent_px: f32,
) -> Element<'a, M> {
    let has_top = top_extent_px.is_finite() && top_extent_px > 0.0 && base_color.a > 0.001;
    let has_bottom = bottom_extent_px.is_finite() && bottom_extent_px > 0.0 && base_color.a > 0.001;

    if !has_top && !has_bottom {
        return content;
    }

    let mut overlay = Column::new().width(Length::Fill).height(Length::Fill);
    if has_top {
        overlay = overlay.push(edge_fade_strip(FadeEdge::Top, base_color, top_extent_px));
    }
    overlay = overlay.push(Space::new().width(Length::Fill).height(Length::Fill));
    if has_bottom {
        overlay = overlay.push(edge_fade_strip(FadeEdge::Bottom, base_color, bottom_extent_px));
    }

    Stack::new().push(content).push(overlay).into()
}

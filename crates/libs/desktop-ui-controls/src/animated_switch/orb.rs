use std::cell::Cell;
use std::f32::consts::TAU;

use iced::theme::palette;
use iced::time::{Duration, Instant};
use iced::widget::canvas::{self, Frame, Gradient, Path, Stroke, gradient};
use iced::{Color, Element, Event, Point, Rectangle, Renderer, Size, Theme, Vector, mouse, window};

use super::{INSET, LAP, color_bits, draw_border_beam, normalize_f32_bits};

const DIAMETER: f32 = 28.0;
const FRAME_INTERVAL: Duration = Duration::from_millis(33);

pub fn activity_orb<Message: 'static>(running: bool) -> Element<'static, Message> {
    canvas::Canvas::new(ActivityOrb { running }).width(DIAMETER).height(DIAMETER).into()
}

pub(super) struct ActivityOrb {
    pub(super) running: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StaticOrbCacheKey {
    text_rgba: [u32; 4],
    width_bits: u32,
    height_bits: u32,
}

impl StaticOrbCacheKey {
    fn new(text: Color, size: Size) -> Self {
        Self {
            text_rgba: color_bits(text),
            width_bits: normalize_f32_bits(size.width),
            height_bits: normalize_f32_bits(size.height),
        }
    }
}

#[derive(Default)]
pub(super) struct Motion {
    pub(super) started_at: Option<Instant>,
    pub(super) progress: f32,
    static_cache: canvas::Cache,
    static_key: Cell<Option<StaticOrbCacheKey>>,
    #[cfg(test)]
    pub(super) static_render_count: Cell<usize>,
}

impl<Message> canvas::Program<Message> for ActivityOrb {
    type State = Motion;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let Event::Window(window::Event::RedrawRequested(now)) = event else { return None };
        if !self.running {
            state.started_at = None;
            state.progress = 0.0;
            return None;
        }

        let start = *state.started_at.get_or_insert(*now);
        let elapsed = now.saturating_duration_since(start);
        state.progress = (elapsed.as_secs_f64() / LAP.as_secs_f64()).fract() as f32;
        Some(canvas::Action::request_redraw_at(*now + FRAME_INTERVAL))
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let radius = bounds.width.min(bounds.height) * 0.5;
        if radius <= 3.0 {
            return Vec::new();
        }

        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let core_radius = radius - 3.0;
        let ink = theme.palette().text;
        if !self.running {
            let key = StaticOrbCacheKey::new(ink, bounds.size());
            if state.static_key.get() != Some(key) {
                state.static_cache.clear();
                state.static_key.set(Some(key));
            }
            let geometry = state.static_cache.draw(renderer, bounds.size(), |frame| {
                #[cfg(test)]
                state.static_render_count.set(state.static_render_count.get() + 1);
                let core = Path::circle(center, core_radius);
                frame.stroke(
                    &Path::circle(center, radius - INSET),
                    Stroke::default().with_width(1.0).with_color(ink.scale_alpha(0.21)),
                );
                frame.fill(&core, ink.scale_alpha(0.13));
            });
            return vec![geometry];
        }

        let core = Path::circle(center, core_radius);
        let mut frame = Frame::new(renderer, bounds.size());
        frame.stroke(
            &Path::circle(center, radius - INSET),
            Stroke::default().with_width(1.0).with_color(ink.scale_alpha(0.21)),
        );
        draw_core(&mut frame, &core, center, core_radius, state.progress * TAU);
        draw_border_beam(&mut frame, theme, radius, state.progress);
        vec![frame.into_geometry()]
    }
}

fn draw_core(frame: &mut Frame, core: &Path, center: Point, radius: f32, phase: f32) {
    let extent = Vector::new(radius, radius);
    let highlight = Color::from_rgb8(172, 108, 239);
    let colors = [
        (0.0, Color::from_rgb8(64, 46, 153)),
        (0.5, Color::from_rgb8(111, 49, 193)),
        (1.0, Color::from_rgb8(77, 40, 163)),
    ];
    let mut fill = gradient::Linear::new(center - extent, center + extent);
    for (offset, color) in colors {
        let wave = (0.5 + 0.5 * (offset * TAU - phase).cos()).powi(2);
        fill = fill.add_stop(offset, palette::mix(color, highlight, wave * 0.8));
    }
    frame.fill(core, Gradient::Linear(fill));

    for (offset, orbit, size) in
        [(0.0, 0.45, 1.0), (1.9, 0.68, 0.7), (3.7, 0.30, 0.9), (5.2, 0.72, 0.6)]
    {
        let angle = phase + offset;
        let (sin, cos) = angle.sin_cos();
        let position = center + Vector::new(cos, sin * 0.65) * (radius * orbit);
        let alpha = 0.55 - 0.24 * sin;
        let color = Color::from_rgb8(246, 232, 255).scale_alpha(alpha);
        frame.fill(&Path::circle(position, size), color);
    }
}

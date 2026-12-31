use std::cell::Cell;
use std::f32::consts::{FRAC_PI_2, TAU};

use crate::system_settings_common::{icon_svg, rounded_action_btn_style};
use desktop_assets::assets::Icon;
use iced::theme::palette;
use iced::time::{Duration, Instant};
use iced::widget::canvas::{self, Frame, Gradient, Path, gradient};
use iced::widget::{button, row, stack, svg, text};
use iced::{
    Alignment, Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
    mouse, window,
};

mod orb;
pub use orb::activity_orb;

const BUTTON_RADIUS: f32 = 8.0;
const INSET: f32 = 0.85;
const HALF_WIDTH: f32 = 0.70;
const LAP: Duration = Duration::from_millis(3_200);
const PAUSE: Duration = Duration::from_millis(500);
const PULSE_DURATION: Duration = Duration::from_millis(650);
const FRAME_INTERVAL: Duration = Duration::from_millis(16);

pub(self) fn normalize_f32_bits(value: f32) -> u32 {
    if value == 0.0 || !value.is_finite() { 0.0_f32.to_bits() } else { value.to_bits() }
}

pub(self) fn color_bits(color: Color) -> [u32; 4] {
    [
        normalize_f32_bits(color.r),
        normalize_f32_bits(color.g),
        normalize_f32_bits(color.b),
        normalize_f32_bits(color.a),
    ]
}

pub fn animated_switch<'a, Message: Clone + 'a>(
    label: &'a str,
    icon: Icon,
    active: bool,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let enabled = on_press.is_some();
    let icon = icon_svg(icon, 12.0)
        .style(|theme, _| svg::Style { color: Some(theme.palette().text.scale_alpha(0.72)) });
    let content = row![icon, text(label).size(12)].spacing(5).align_y(Alignment::Center);
    let toggle = button(content)
        .padding([5, 8])
        .style(move |theme, status| {
            let mut style = rounded_action_btn_style(theme, status);
            let accent = theme.palette().primary;
            style.border.radius = BUTTON_RADIUS.into();
            if status != button::Status::Disabled {
                let tint = match status {
                    button::Status::Pressed => 0.18,
                    button::Status::Hovered => 0.12,
                    _ if active => 0.11,
                    _ => 0.055,
                };
                style.background = Some(accent.scale_alpha(tint).into());
                style.border.color = accent.scale_alpha(if active { 0.35 } else { 0.14 });
            }
            style
        })
        .on_press_maybe(on_press);
    with_border_beam_pulse(toggle.into(), BUTTON_RADIUS, enabled, true, Some(active))
}

pub fn with_border_beam<'a, Message: 'a>(
    content: Element<'a, Message>,
    radius: f32,
    enabled: bool,
    hover_only: bool,
) -> Element<'a, Message> {
    with_border_beam_pulse(content, radius, enabled, hover_only, None)
}

fn with_border_beam_pulse<'a, Message: 'a>(
    content: Element<'a, Message>,
    radius: f32,
    enabled: bool,
    hover_only: bool,
    pulse_token: Option<bool>,
) -> Element<'a, Message> {
    let beam = canvas::Canvas::new(BorderBeam { enabled, radius, hover_only, pulse_token })
        .width(Length::Fill)
        .height(Length::Fill);
    stack![content, beam].into()
}

struct BorderBeam {
    enabled: bool,
    radius: f32,
    hover_only: bool,
    pulse_token: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BeamCacheKey {
    width_bits: u32,
    height_bits: u32,
    radius_bits: u32,
    primary_rgba: [u32; 4],
    progress_bits: u32,
}

impl BeamCacheKey {
    fn new(size: Size, radius: f32, primary: Color, progress: f32) -> Self {
        Self {
            width_bits: normalize_f32_bits(size.width),
            height_bits: normalize_f32_bits(size.height),
            radius_bits: normalize_f32_bits(radius),
            primary_rgba: color_bits(primary),
            progress_bits: normalize_f32_bits(progress),
        }
    }
}

#[derive(Default)]
struct Motion {
    lap_starts_at: Option<Instant>,
    progress: f32,
    was_hovered: bool,
    last_pulse_token: Option<bool>,
    pulse_until: Option<Instant>,
    cache: canvas::Cache,
    cache_key: Cell<Option<BeamCacheKey>>,
    #[cfg(test)]
    render_count: Cell<usize>,
}

impl Motion {
    fn clear_animation(&mut self) {
        self.lap_starts_at = None;
        self.progress = 0.0;
        self.pulse_until = None;
    }
}

impl<Message> canvas::Program<Message> for BorderBeam {
    type State = Motion;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                if !self.enabled || !self.hover_only {
                    state.was_hovered = false;
                    return None;
                }
                let is_hovered = cursor.is_over(bounds);
                if is_hovered == state.was_hovered {
                    return None;
                }
                state.was_hovered = is_hovered;
                if is_hovered {
                    return Some(canvas::Action::request_redraw());
                }
                if state.pulse_until.is_none() && state.lap_starts_at.is_some() {
                    state.clear_animation();
                    return Some(canvas::Action::request_redraw());
                }
                None
            }
            Event::Window(window::Event::RedrawRequested(now)) => {
                let is_hovered = cursor.is_over(bounds);
                state.was_hovered = self.enabled && self.hover_only && is_hovered;

                let toggled = match (state.last_pulse_token, self.pulse_token) {
                    (Some(previous), Some(current)) => previous != current,
                    _ => false,
                };
                if self.pulse_token.is_some() {
                    state.last_pulse_token = self.pulse_token;
                }

                if !self.enabled {
                    state.clear_animation();
                    return None;
                }

                if toggled {
                    state.pulse_until = Some(*now + PULSE_DURATION);
                    if state.lap_starts_at.is_none() {
                        state.lap_starts_at = Some(*now);
                    }
                }
                if state.pulse_until.is_some_and(|until| *now >= until) {
                    state.pulse_until = None;
                }

                let in_pulse = state.pulse_until.is_some();
                if self.hover_only && !is_hovered && !in_pulse {
                    state.clear_animation();
                    return None;
                }

                if self.hover_only
                    && !is_hovered
                    && let Some(until) = state.pulse_until
                {
                    let start = *state.lap_starts_at.get_or_insert(*now);
                    let elapsed = now.saturating_duration_since(start);
                    state.progress =
                        (elapsed.as_secs_f32() / PULSE_DURATION.as_secs_f32()).clamp(0.0, 1.0);
                    return Some(canvas::Action::request_redraw_at(
                        (*now + FRAME_INTERVAL).min(until),
                    ));
                }

                let start = state.lap_starts_at.get_or_insert(*now);
                if *now < *start {
                    return Some(canvas::Action::request_redraw_at(*start));
                }
                let elapsed = now.saturating_duration_since(*start);
                if elapsed >= LAP {
                    state.progress = 0.0;
                    *start = *now + PAUSE;
                    return Some(canvas::Action::request_redraw_at(*start));
                }

                state.progress = elapsed.as_secs_f32() / LAP.as_secs_f32();
                Some(canvas::Action::request_redraw_at((*now + FRAME_INTERVAL).min(*start + LAP)))
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        if !self.enabled
            || (self.hover_only && state.lap_starts_at.is_none())
            || bounds.width <= 2.0 * INSET
            || bounds.height <= 2.0 * INSET
        {
            return Vec::new();
        }

        let key =
            BeamCacheKey::new(bounds.size(), self.radius, theme.palette().primary, state.progress);
        if state.cache_key.get() != Some(key) {
            state.cache.clear();
            state.cache_key.set(Some(key));
        }

        let geometry = state.cache.draw(renderer, bounds.size(), |frame| {
            #[cfg(test)]
            state.render_count.set(state.render_count.get() + 1);
            draw_border_beam(frame, theme, self.radius, state.progress);
        });
        vec![geometry]
    }
}

fn draw_border_beam(frame: &mut Frame, theme: &Theme, radius: f32, progress: f32) {
    let border = RoundedBorder::new(frame.size(), radius);
    let light_length = border.perimeter * 0.34;
    let peak = border.perimeter * progress;
    const PEAK_POSITION: f32 = 0.75;
    const SUBDIVISIONS: u16 = 32;
    let sample = |index| {
        let portion = f32::from(index) / f32::from(SUBDIVISIONS);
        let (point, normal) = border.sample(peak + (portion - PEAK_POSITION) * light_length);
        let violet = Color::from_rgb8(146, 120, 241);
        let tint = if portion <= PEAK_POSITION {
            palette::mix(Color::from_rgb8(66, 194, 180), violet, portion / PEAK_POSITION)
        } else {
            palette::mix(
                violet,
                theme.palette().primary,
                (portion - PEAK_POSITION) / (1.0 - PEAK_POSITION),
            )
        };
        let opacity = (portion / PEAK_POSITION).min((1.0 - portion) / (1.0 - PEAK_POSITION));
        (point, normal * HALF_WIDTH, tint.scale_alpha(opacity))
    };

    let mut previous = sample(0);
    for index in 1..=SUBDIVISIONS {
        let (from, from_normal, from_color) = previous;
        let (to, to_normal, to_color) = sample(index);
        let strip = Path::new(|path| {
            path.move_to(from + from_normal);
            path.line_to(to + to_normal);
            path.line_to(to - to_normal);
            path.line_to(from - from_normal);
            path.close();
        });
        let paint =
            gradient::Linear::new(from, to).add_stop(0.0, from_color).add_stop(1.0, to_color);
        frame.fill(&strip, Gradient::Linear(paint));
        previous = (to, to_normal, to_color);
    }
}

struct RoundedBorder {
    size: Size,
    radius: f32,
    perimeter: f32,
}

impl RoundedBorder {
    fn new(size: Size, radius: f32) -> Self {
        let size = Size::new(size.width - 2.0 * INSET, size.height - 2.0 * INSET);
        let radius = (radius - INSET).min(size.width.min(size.height) * 0.5);
        let perimeter = 2.0 * (size.width + size.height - 4.0 * radius) + TAU * radius;
        Self { size, radius, perimeter }
    }

    fn sample(&self, distance: f32) -> (Point, Vector) {
        let radius = self.radius;
        let horizontal = self.size.width - 2.0 * radius;
        let vertical = self.size.height - 2.0 * radius;
        let left = INSET + radius;
        let right = INSET + self.size.width - radius;
        let top = INSET + radius;
        let bottom = INSET + self.size.height - radius;
        let down = Vector::new(0.0, 1.0);
        let rightward = Vector::new(1.0, 0.0);
        let edges = [
            (Point::new(right, bottom), -rightward, down, horizontal),
            (Point::new(left, bottom), -down, -rightward, vertical),
            (Point::new(left, top), rightward, -down, horizontal),
            (Point::new(right, top), down, rightward, vertical),
        ];

        let mut remaining = (distance + horizontal * 0.5).rem_euclid(self.perimeter);
        let corner_length = FRAC_PI_2 * radius;
        for (start, tangent, normal, length) in edges {
            if remaining <= length {
                return (start + tangent * remaining + normal * radius, normal);
            }
            remaining -= length;
            if remaining <= corner_length {
                let (sin, cos) = (remaining / radius).sin_cos();
                let corner_normal = normal * cos + tangent * sin;
                return (start + tangent * length + corner_normal * radius, corner_normal);
            }
            remaining -= corner_length;
        }
        (Point::new(right, bottom + radius), down)
    }
}

#[cfg(test)]
#[path = "animated_switch_tests.rs"]
mod animated_switch_tests;

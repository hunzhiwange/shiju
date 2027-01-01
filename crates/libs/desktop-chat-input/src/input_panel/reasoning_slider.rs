use std::f32::consts::TAU;

use iced::advanced::Renderer as _;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, renderer, widget::tree};
use iced::mouse;
use iced::theme::palette;
use iced::time::{Duration, Instant};
use iced::{
    Border, Color, Degrees, Element, Event, Length, Point, Rectangle, Size, Theme, gradient,
};
use vw_api_chat_identity::ReasoningEffortDto;

use super::super::reasoning_message::Message;
use super::{HANDLE_RADIUS, SLIDER_HEIGHT, reasoning_effort_message};

const SNAP_DURATION: Duration = Duration::from_millis(180);
const GLOW_FRAME_INTERVAL: Duration = Duration::from_millis(33);

#[cfg(test)]
#[path = "reasoning_slider_tests.rs"]
mod tests;

struct Snap {
    from: f32,
    to: f32,
    started: Instant,
}

struct TrackAnimation {
    started: Instant,
    elapsed: f32,
}

struct State {
    position: f32,
    committed: usize,
    dragging: bool,
    grab_offset: f32,
    modifiers: iced::keyboard::Modifiers,
    touch: Option<iced::touch::Finger>,
    snap: Option<Snap>,
    track_animation: Option<TrackAnimation>,
    identity: String,
}

impl State {
    fn new(selected: usize, identity: String) -> Self {
        Self {
            position: selected as f32,
            committed: selected,
            dragging: false,
            grab_offset: 0.0,
            modifiers: iced::keyboard::Modifiers::default(),
            touch: None,
            snap: None,
            track_animation: None,
            identity,
        }
    }

    fn animate(&mut self, now: Instant) {
        if let Some(snap) = &self.snap {
            let progress = (now.saturating_duration_since(snap.started).as_secs_f32()
                / SNAP_DURATION.as_secs_f32())
            .clamp(0.0, 1.0);
            self.position = snap.from + (snap.to - snap.from) * (1.0 - (1.0 - progress).powi(3));
            if progress >= 1.0 {
                self.position = snap.to;
                self.snap = None;
            }
        }
    }

    fn release(&mut self, now: Instant) -> usize {
        let target = self.position.round() as usize;
        self.dragging = false;
        self.touch = None;
        self.committed = target;
        self.snap = Some(Snap { from: self.position, to: target as f32, started: now });
        target
    }
}

pub(crate) struct ReasoningSlider<M> {
    pub(crate) selected: usize,
    pub(crate) options: Vec<M>,
    pub(crate) highest: Option<usize>,
    pub(crate) identity: String,
    pub(crate) enabled: bool,
}

impl ReasoningSlider<Message> {
    pub(super) fn model(
        selected: usize,
        options: Vec<Option<ReasoningEffortDto>>,
        identity: String,
    ) -> Self {
        use ReasoningEffortDto::{High, Low, Max, Medium, Minimal, Xhigh};

        let highest = [Max, Xhigh, High, Medium, Low, Minimal]
            .into_iter()
            .find_map(|effort| options.iter().position(|value| *value == Some(effort)));
        Self {
            selected,
            options: options.into_iter().map(reasoning_effort_message).collect(),
            highest,
            identity,
            enabled: true,
        }
    }
}

impl<M> ReasoningSlider<M> {
    pub(super) fn is_highest_selected(&self) -> bool {
        self.highest == Some(self.selected)
    }

    fn maximum(&self) -> f32 {
        self.options.len().saturating_sub(1).max(1) as f32
    }

    fn locate(&self, x: f32, bounds: Rectangle) -> f32 {
        ((x - bounds.x - HANDLE_RADIUS) / (bounds.width - 2.0 * HANDLE_RADIUS).max(1.0))
            .clamp(0.0, 1.0)
            * self.maximum()
    }
}

impl<M: Clone> Widget<M, Theme, iced::Renderer> for ReasoningSlider<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::new(self.selected, self.identity.clone()))
    }

    fn diff(&self, tree: &mut tree::Tree) {
        let state = tree.state.downcast_mut::<State>();
        if state.identity != self.identity || state.committed != self.selected {
            *state = State::new(self.selected, self.identity.clone());
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(SLIDER_HEIGHT))
    }

    fn layout(
        &mut self,
        _tree: &mut tree::Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fill, SLIDER_HEIGHT)
    }

    fn update(
        &mut self,
        tree: &mut tree::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        if let Event::Window(iced::window::Event::RedrawRequested(now)) = event {
            state.animate(*now);
            if self.is_highest_selected() && bounds.intersects(viewport) {
                let animation = state
                    .track_animation
                    .get_or_insert(TrackAnimation { started: *now, elapsed: 0.0 });
                animation.elapsed = now.saturating_duration_since(animation.started).as_secs_f32();
                shell.request_redraw_at(*now + GLOW_FRAME_INTERVAL);
            } else {
                state.track_animation = None;
            }
            if state.snap.is_some() {
                shell.request_redraw();
            }
            return;
        }
        if !self.enabled {
            return;
        }
        if matches!(event, Event::Window(iced::window::Event::Unfocused)) && state.dragging {
            *state = State::new(state.committed, self.identity.clone());
            shell.request_redraw();
            return;
        }
        if let Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers)) = event {
            state.modifiers = *modifiers;
        }
        if !state.dragging && cursor.is_over(bounds) {
            use iced::keyboard::{Event as KeyEvent, Key, key::Named};
            let direction = match event {
                Event::Keyboard(KeyEvent::KeyPressed {
                    key: Key::Named(Named::ArrowUp), ..
                }) => Some(1.0),
                Event::Keyboard(KeyEvent::KeyPressed {
                    key: Key::Named(Named::ArrowDown), ..
                }) => Some(-1.0),
                Event::Mouse(mouse::Event::WheelScrolled { delta })
                    if state.modifiers.control() =>
                {
                    let (mouse::ScrollDelta::Lines { y, .. }
                    | mouse::ScrollDelta::Pixels { y, .. }) = delta;
                    Some(if *y < 0.0 { -1.0 } else { 1.0 })
                }
                _ => None,
            };
            if let Some(direction) = direction {
                let now = Instant::now();
                state.animate(now);
                let target =
                    (state.committed as f32 + direction).clamp(0.0, self.maximum()) as usize;
                state.committed = target;
                state.snap = Some(Snap { from: state.position, to: target as f32, started: now });
                shell.publish(self.options[target].clone());
                shell.capture_event();
                shell.request_redraw();
                return;
            }
        }
        let press = match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => cursor.position(),
            Event::Touch(iced::touch::Event::FingerPressed { position, .. }) => Some(*position),
            _ => None,
        };
        if let Some(point) = press.filter(|point| bounds.contains(*point)) {
            state.animate(Instant::now());
            let center = bounds.x
                + HANDLE_RADIUS
                + state.position / self.maximum() * (bounds.width - HANDLE_RADIUS * 2.0);
            state.grab_offset =
                if (point.x - center).abs() <= HANDLE_RADIUS { point.x - center } else { 0.0 };
            state.position = self.locate(point.x - state.grab_offset, bounds);
            state.dragging = true;
            state.snap = None;
            state.touch = match event {
                Event::Touch(iced::touch::Event::FingerPressed { id, .. }) => Some(*id),
                _ => None,
            };
            shell.capture_event();
            shell.request_redraw();
        } else if state.dragging {
            let moved = match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) if state.touch.is_none() => {
                    Some(*position)
                }
                Event::Touch(iced::touch::Event::FingerMoved { id, position })
                    if state.touch == Some(*id) =>
                {
                    Some(*position)
                }
                _ => None,
            };
            if let Some(point) = moved {
                state.position = self.locate(point.x - state.grab_offset, bounds);
                shell.capture_event();
                shell.request_redraw();
            }
            let released = match event {
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    state.touch.is_none()
                }
                Event::Touch(
                    iced::touch::Event::FingerLifted { id, .. }
                    | iced::touch::Event::FingerLost { id, .. },
                ) => state.touch == Some(*id),
                _ => false,
            };
            if released {
                let point = match event {
                    Event::Touch(iced::touch::Event::FingerLifted { position, .. }) => {
                        Some(*position)
                    }
                    Event::Mouse(_) => cursor.position(),
                    _ => None,
                };
                if let Some(point) = point {
                    state.position = self.locate(point.x - state.grab_offset, bounds);
                }
                let target = state.release(Instant::now());
                shell.publish(self.options[target].clone());
                shell.capture_event();
                shell.request_redraw();
            }
        }
    }

    fn draw(
        &self,
        tree: &tree::Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let highest = self.is_highest_selected();
        let center = Point::new(
            bounds.x
                + HANDLE_RADIUS
                + state.position / self.maximum() * (bounds.width - HANDLE_RADIUS * 2.0),
            bounds.center_y(),
        );
        let track = Rectangle { y: center.y - 10.0, height: 20.0, ..bounds };
        let track_radius = track.height / 2.0;
        let track_palette = theme.extended_palette().background.strong;
        renderer.fill_quad(rounded_quad(track, track_radius), track_palette.color);
        if state.position > 0.0 {
            let fill_bounds = Rectangle { width: (center.x - track.x).max(track.height), ..track };
            if highest {
                let elapsed =
                    state.track_animation.as_ref().map_or(0.0, |animation| animation.elapsed);
                draw_highest_effort_track(renderer, fill_bounds, elapsed);
            } else {
                let start = Color::from_rgb8(32, 103, 216);
                let end = Color::from_rgb8(132, 47, 185);
                let fill = gradient::Linear::new(Degrees(90.0))
                    .add_stop(0.0, start)
                    .add_stop(1.0, palette::mix(start, end, fill_bounds.width / track.width));
                renderer.fill_quad(rounded_quad(fill_bounds, track_radius), fill);
            }
        }
        for index in 0..self.options.len() {
            let x = bounds.x
                + HANDLE_RADIUS
                + index as f32 / self.maximum() * (bounds.width - HANDLE_RADIUS * 2.0);
            let (radius, color) = match (x < center.x, highest) {
                (true, true) => (1.5, Color::WHITE.scale_alpha(0.65)),
                (true, false) => (3.0, Color::WHITE),
                (false, _) => (3.0, track_palette.text),
            };
            renderer.fill_quad(dot(Point::new(x, center.y), radius), color);
        }
        renderer.fill_quad(
            renderer::Quad {
                border: Border {
                    width: 1.0,
                    color: theme.palette().text.scale_alpha(0.24),
                    radius: HANDLE_RADIUS.into(),
                },
                bounds: Rectangle::new(
                    Point::new(center.x - HANDLE_RADIUS, center.y - HANDLE_RADIUS),
                    Size::new(HANDLE_RADIUS * 2.0, HANDLE_RADIUS * 2.0),
                ),
                ..renderer::Quad::default()
            },
            Color::WHITE,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &tree::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if !self.enabled {
            mouse::Interaction::None
        } else if tree.state.downcast_ref::<State>().dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::None
        }
    }
}

fn rounded_quad(bounds: Rectangle, radius: f32) -> renderer::Quad {
    renderer::Quad { bounds, border: Border::default().rounded(radius), ..Default::default() }
}

fn dot(center: Point, radius: f32) -> renderer::Quad {
    rounded_quad(
        Rectangle::new(
            Point::new(center.x - radius, center.y - radius),
            Size::new(radius * 2.0, radius * 2.0),
        ),
        radius,
    )
}

fn draw_highest_effort_track(renderer: &mut iced::Renderer, bounds: Rectangle, elapsed: f32) {
    let colors = [
        Color::from_rgb8(64, 46, 153),
        Color::from_rgb8(86, 46, 183),
        Color::from_rgb8(111, 49, 193),
        Color::from_rgb8(105, 46, 184),
        Color::from_rgb8(77, 40, 163),
    ];
    let highlight = Color::from_rgb8(172, 108, 239);
    let mut fill = gradient::Linear::new(Degrees(90.0));
    for (index, color) in colors.into_iter().enumerate() {
        let offset = index as f32 / (colors.len() - 1) as f32;
        let wave = (0.5 + 0.5 * (TAU * (offset - 0.45 - elapsed * 0.18)).cos()).powi(2);
        fill = fill.add_stop(offset, palette::mix(color, highlight, wave * 0.8));
    }
    let track_radius = bounds.height / 2.0;
    renderer.fill_quad(rounded_quad(bounds, track_radius), fill);

    let inset = track_radius + 2.0;
    let width = bounds.width - 2.0 * inset;
    if width <= 0.0 {
        return;
    }
    let stars = [
        (-3.5, 0.9),
        (4.2, 1.1),
        (-4.4, 0.7),
        (2.7, 0.8),
        (-2.9, 1.1),
        (4.5, 0.8),
        (-4.0, 1.2),
        (3.1, 0.7),
        (-2.5, 0.9),
        (4.0, 1.2),
        (-4.2, 0.7),
        (3.0, 0.9),
    ];
    for (index, (y, radius)) in stars.into_iter().enumerate() {
        let offset = (index as f32 + 0.5) / stars.len() as f32;
        let phase = index as f32 * 2.4;
        let speed = 0.041 + (index % 3) as f32 * 0.007;
        let progress = (offset + elapsed * speed).fract();
        let fade = (progress.min(1.0 - progress) * 10.0).min(1.0);
        let alpha = (0.58 + 0.24 * (elapsed * 2.2 + phase).cos()) * fade;
        let center = Point::new(
            bounds.x + inset + progress * width,
            bounds.center_y() + y + 1.4 * (elapsed * 1.4 + phase).sin(),
        );
        renderer.fill_quad(dot(center, radius), Color::from_rgb8(246, 232, 255).scale_alpha(alpha));
    }
}

impl<'a, M: Clone + 'a> From<ReasoningSlider<M>> for Element<'a, M> {
    fn from(slider: ReasoningSlider<M>) -> Self {
        Self::new(slider)
    }
}

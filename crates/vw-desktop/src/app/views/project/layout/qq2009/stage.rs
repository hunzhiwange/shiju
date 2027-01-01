mod model;
mod renderer;

use crate::app::Message;
use iced::time::{Duration, Instant};
use iced::widget::{
    Shader,
    shader::{Action, Program},
};
use iced::{Element, Event, Length, Point, Rectangle, mouse, window};
use std::f32::consts::TAU;

pub(super) fn view<'a>(peer: bool) -> Element<'a, Message> {
    Shader::new(Actor { peer }).width(Length::Fill).height(Length::Fill).into()
}

struct Actor {
    peer: bool,
}

struct Drag {
    origin: Point,
    yaw: f32,
    moved: bool,
}

#[derive(Default)]
struct State {
    last: Option<Instant>,
    time: f32,
    gaze: [f32; 2],
    yaw: f32,
    drag: Option<Drag>,
    reaction: Option<f32>,
    paused: bool,
}

impl Program<Message> for Actor {
    type State = State;
    type Primitive = renderer::Frame;

    fn update(
        &self,
        state: &mut State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        use mouse::Event as Mouse;
        let over = cursor.is_over(bounds);
        match event {
            Event::Window(window::Event::Unfocused) => {
                state.drag = None;
                state.paused = true;
                state.last = None;
                None
            }
            Event::Window(window::Event::Focused) => {
                state.paused = false;
                Some(Action::request_redraw())
            }
            Event::Window(window::Event::RedrawRequested(now)) if !state.paused => {
                let dt = state
                    .last
                    .replace(*now)
                    .map_or(0., |prev| now.saturating_duration_since(prev).as_secs_f32().min(0.1));
                state.time += dt;
                if state.reaction.is_some_and(|start| state.time - start >= 1.6) {
                    state.reaction = None;
                }
                let target = match cursor.position_in(bounds) {
                    Some(p) if state.drag.is_none() => {
                        [2. * p.x / bounds.width - 1., 2. * p.y / bounds.height - 1.]
                    }
                    _ => [0.; 2],
                };
                for (axis, goal) in state.gaze.iter_mut().zip(target) {
                    *axis += (goal - *axis) * (1. - (-12. * dt).exp());
                }
                let ms =
                    if over || state.drag.is_some() || state.reaction.is_some() { 32 } else { 66 };
                Some(Action::request_redraw_at(*now + Duration::from_millis(ms)))
            }
            Event::Mouse(Mouse::ButtonPressed(mouse::Button::Left)) if over => {
                state.drag =
                    Some(Drag { origin: cursor.position()?, yaw: state.yaw, moved: false });
                Some(Action::request_redraw().and_capture())
            }
            Event::Mouse(Mouse::CursorMoved { position }) => {
                let drag = state.drag.as_mut()?;
                drag.moved |= position.distance(drag.origin) >= 4.;
                if drag.moved {
                    state.yaw = (drag.yaw
                        + TAU * (position.x - drag.origin.x) / bounds.width.max(1.))
                    .rem_euclid(TAU);
                }
                Some(Action::request_redraw().and_capture())
            }
            Event::Mouse(Mouse::ButtonReleased(mouse::Button::Left)) => {
                let drag = state.drag.take()?;
                if over && !drag.moved {
                    state.reaction = Some(state.time);
                }
                Some(Action::request_redraw().and_capture())
            }
            Event::Mouse(Mouse::CursorLeft) => {
                state.drag = None;
                None
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        state: &State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.drag.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(&self, state: &State, _: mouse::Cursor, bounds: Rectangle) -> renderer::Frame {
        renderer::Frame::new(self.peer, state, bounds)
    }
}

//! The local voice orb animates within its fixed circular boundary.
use std::f32::consts::{PI, TAU};
use std::time::Duration;

use iced::time::Instant;
use iced::widget::canvas::{self, Frame, Geometry, LineCap, Path, Stroke, gradient};
use iced::{Color, Element, Event, Point, Rectangle, Renderer, Theme, color, mouse, window};

use super::voice_chat::Stage;

const SIZE: f32 = 96.0;
const FRAME_INTERVAL: Duration = Duration::from_millis(33);

pub(super) fn view<Message: 'static>(stage: Stage, muted: bool) -> Element<'static, Message> {
    canvas::Canvas::new(Moon { stage, muted }).width(SIZE).height(SIZE).into()
}

struct Moon {
    stage: Stage,
    muted: bool,
}

struct Motion {
    stage: Stage,
    started: Instant,
    elapsed: f32,
}

impl<Message> canvas::Program<Message> for Moon {
    type State = Option<Motion>;

    fn update(
        &self,
        motion: &mut Self::State,
        event: &Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return None;
        };
        if self.stage == Stage::Ready {
            *motion = None;
            return None;
        }
        let started = motion
            .as_ref()
            .filter(|motion| motion.stage == self.stage)
            .map_or(*now, |motion| motion.started);
        *motion = Some(Motion {
            stage: self.stage,
            started,
            elapsed: now.saturating_duration_since(started).as_secs_f32(),
        });
        Some(canvas::Action::request_redraw_at(*now + FRAME_INTERVAL))
    }

    fn draw(
        &self,
        motion: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let elapsed = motion
            .as_ref()
            .filter(|motion| motion.stage == self.stage)
            .map_or(0.0, |motion| motion.elapsed);
        let (tilt, shift) = match self.stage {
            Stage::Ready => (0.0, 0.0),
            Stage::Listening | Stage::Recording => {
                (0.12 * (elapsed * 2.2).sin(), 0.08 * (elapsed * 3.1).sin())
            }
            Stage::Preparing | Stage::Recognizing | Stage::WaitingModel => {
                (0.36 * (elapsed * 1.45).sin(), 0.17 * (elapsed * 1.9).sin())
            }
            Stage::Speaking => (0.20 * (elapsed * 2.4).sin(), 0.12 * (elapsed * 3.6).sin()),
        };

        let mut frame = Frame::new(renderer, bounds.size());
        let center = frame.center();
        let radius = (bounds.width.min(bounds.height) / 2.0 - 1.0).max(0.5);
        let circle = Path::circle(center, radius);
        let (dy, dx) = (1.05 + tilt).sin_cos();
        let from = Point::new(center.x - radius * dx, center.y - radius * dy);
        let to = Point::new(center.x + radius * dx, center.y + radius * dy);
        let [shade, blue, highlight, rim] = match (theme.extended_palette().is_dark, self.muted) {
            (false, false) => {
                [color!(0x3066eb), color!(0x8fb6ff), color!(0xeef5ff), color!(0xb8ceff)]
            }
            (true, false) => {
                [color!(0x234cbe), color!(0x5c87ee), color!(0xc9e0ff), color!(0x778fd7)]
            }
            (false, true) => {
                [color!(0x748399), color!(0xaab7c9), color!(0xe1e9f2), color!(0xbcc8d8)]
            }
            (true, true) => {
                [color!(0x37485f), color!(0x627188), color!(0xa7b2c3), color!(0x6c7e96)]
            }
        };
        frame.fill(
            &circle,
            gradient::Linear::new(from, to)
                .add_stop(0.0, shade)
                .add_stop(0.46 + shift, blue)
                .add_stop(0.68 + shift, highlight)
                .add_stop(1.0, rim),
        );

        if self.stage == Stage::Speaking {
            for (height, phase, alpha) in [(0.0, 0.0, 0.58), (0.17, 1.5, 0.32)] {
                let wave = Path::new(|path| {
                    path.move_to(Point::new(center.x - 0.72 * radius, center.y + height * radius));
                    for step in 1..=24 {
                        let progress = step as f32 / 24.0;
                        let x = 1.44 * progress - 0.72;
                        let envelope = (progress * PI).sin();
                        let ripple = (progress * TAU * 1.4 - elapsed * 5.2 + phase).sin();
                        let y = height + 0.20 * ripple * envelope;
                        path.line_to(Point::new(center.x + x * radius, center.y + y * radius));
                    }
                });
                frame.stroke(
                    &wave,
                    Stroke::default()
                        .with_width(radius * 0.028)
                        .with_line_cap(LineCap::Round)
                        .with_color(Color::WHITE.scale_alpha(alpha * (elapsed * 4.0).min(1.0))),
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

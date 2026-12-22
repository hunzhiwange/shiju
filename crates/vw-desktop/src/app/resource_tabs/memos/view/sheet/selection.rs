use super::*;
use iced::widget::canvas::{self, Event};
use iced::{Point, Rectangle, Renderer, Size, keyboard, mouse, window};

pub(super) struct Layer {
    pub rows: Vec<u16>,
    pub column_width: f32,
    pub anchor: u16,
    pub columns: Option<std::ops::RangeInclusive<u16>>,
    pub selected: std::ops::Range<usize>,
    pub top: f32,
    pub height: f32,
}

impl Layer {
    fn hit(&self, position: Point) -> Option<u16> {
        let x = position.x - INDEX - 1.0;
        let y = position.y - self.top;
        if x < 0.0 || y < 0.0 {
            return None;
        }
        let col = (x / (self.column_width + 1.0)) as u16;
        let row = self.rows.get((y / (self.height + 1.0)) as usize)?;
        Some(*row * Sheet::MAX_COLUMNS + col)
    }
}

#[derive(Default)]
pub(super) struct Drag {
    endpoints: Option<(u16, u16)>,
    shift: bool,
}

impl canvas::Program<Message> for Layer {
    type State = Drag;

    fn update(
        &self,
        drag: &mut Drag,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        // Inside the scrollable the cursor is already translated to grid coordinates.
        // Let the underlying input/button handle ordinary clicks and text selection.
        let hit = || self.hit(cursor.position_in(bounds)?);
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                drag.shift = modifiers.shift();
            }
            Event::Window(window::Event::Unfocused) => *drag = Drag::default(),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                drag.endpoints = None;
                let key = hit()?;
                let anchor = if drag.shift { self.anchor } else { key };
                drag.endpoints = Some((anchor, key));
                if drag.shift {
                    return Some(
                        canvas::Action::publish(send(Action::SelectRange(anchor, key)))
                            .and_capture(),
                    );
                }
            }
            Event::Mouse(
                mouse::Event::CursorMoved { .. }
                | mouse::Event::ButtonReleased(mouse::Button::Left),
            ) => {
                let (anchor, last) = drag.endpoints?;
                let released = matches!(event, Event::Mouse(mouse::Event::ButtonReleased(_)));
                if released {
                    drag.endpoints = None;
                }
                let key = hit()?;
                if key != last {
                    if !released {
                        drag.endpoints = Some((anchor, key));
                    }
                    return Some(canvas::Action::publish(send(Action::SelectRange(anchor, key))));
                }
            }
            _ => {}
        }
        None
    }

    fn draw(
        &self,
        _: &Drag,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let Some(columns) = &self.columns else { return vec![] };
        if self.selected.is_empty() {
            return vec![];
        }
        let pitch = self.column_width + 1.0;
        let x = INDEX + 1.0 + f32::from(*columns.start()) * pitch;
        let y = self.top + self.selected.start as f32 * (self.height + 1.0);
        let width = columns.clone().count() as f32 * pitch - 1.0;
        let height = self.selected.len() as f32 * (self.height + 1.0) - 1.0;
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.stroke_rectangle(
            Point::new(x + 1.0, y + 1.0),
            Size::new(width - 2.0, height - 2.0),
            canvas::Stroke::default().with_width(2.0).with_color(accent(theme)),
        );
        vec![frame.into_geometry()]
    }
}

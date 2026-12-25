use super::*;
use iced::widget::canvas::{self, Event};
use iced::{Point, Rectangle, Renderer, Size, keyboard, mouse, window};

pub(super) struct Layer {
    pub rows: Vec<u16>,
    pub xs: Vec<f32>,
    pub ys: Vec<f32>,
    pub readonly: bool,
    pub anchor: u16,
    pub header_end: Option<u16>,
    pub hovered_column: Option<u16>,
    pub columns: Option<std::ops::RangeInclusive<u16>>,
    pub selected: std::ops::Range<usize>,
}

pub(super) fn edges(start: f32, sizes: impl Iterator<Item = f32>) -> Vec<f32> {
    let mut result = vec![start];
    for size in sizes {
        result.push(result.last().unwrap() + size + 1.0);
    }
    result
}

#[derive(Clone, Copy)]
enum Axis {
    Column(u16),
    Row(u16),
}

#[derive(Clone, Copy)]
struct Resize {
    axis: Axis,
    start: f32,
    size: f32,
    origin: Point,
    current: u16,
}

struct ColumnDrag {
    from: u16,
    origin: Point,
    moved: bool,
    slot: Option<u16>,
}

impl Resize {
    fn update(&mut self, point: Point) {
        let (delta, range) = match self.axis {
            Axis::Column(_) => (point.x - self.origin.x, Sheet::WIDTHS),
            Axis::Row(_) => (point.y - self.origin.y, Sheet::HEIGHTS),
        };
        self.current = ((self.size + delta).round() as u16).clamp(*range.start(), *range.end());
    }
}

impl Layer {
    fn header_column(&self, point: Point, inset: f32) -> Option<u16> {
        self.header_end?;
        if point.y >= HEIGHT {
            return None;
        }
        self.xs
            .windows(2)
            .position(|w| point.x >= w[0] + inset && point.x < w[1] - 1.0 - inset)
            .map(|col| col as u16)
    }

    fn update_column_drag(&self, drag: &mut ColumnDrag, point: Option<Point>) {
        let Some(point) = point else {
            drag.moved = true;
            drag.slot = None;
            return;
        };
        drag.moved |= (point.x - drag.origin.x).abs().max((point.y - drag.origin.y).abs()) >= 5.0;
        drag.slot = (drag.moved
            && point.y < HEIGHT
            && point.x >= self.xs[0]
            && point.x < *self.xs.last().unwrap())
        .then(|| self.xs.windows(2).take_while(|w| point.x >= (w[0] + w[1]) / 2.0).count() as u16);
    }

    fn hit(&self, position: Point) -> Option<u16> {
        let index = |edges: &[f32], v: f32| edges.windows(2).position(|w| v >= w[0] && v < w[1]);
        let col = index(&self.xs, position.x)?;
        let row = self.rows[index(&self.ys, position.y)?];
        Some(row * Sheet::MAX_COLUMNS + col as u16)
    }

    fn resize(&self, origin: Point) -> Option<Resize> {
        if self.readonly {
            return None;
        }
        let edge =
            |edges: &[f32], v: f32| edges.windows(2).position(|w| (v - w[1] + 0.5).abs() <= 3.0);
        let (axis, edges, i) = if let Some(i) = edge(&self.xs, origin.x) {
            (Axis::Column(i as u16), &self.xs, i)
        } else {
            let i = edge(&self.ys, origin.y)?;
            (Axis::Row(self.rows[i]), &self.ys, i)
        };
        let start = edges[i];
        let size = edges[i + 1] - start - 1.0;
        Some(Resize { axis, start, size, origin, current: size.round() as u16 })
    }
}

#[derive(Default)]
pub(super) struct Drag {
    pointer: Option<Point>,
    endpoints: Option<(u16, u16)>,
    shift: bool,
    resize: Option<Resize>,
    column: Option<ColumnDrag>,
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
        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
            drag.pointer = Some(*position);
        }
        if drag.column.is_some() && self.header_end.is_none() {
            drag.column = None;
        }
        if self.header_end.is_some()
            && (matches!(event, Event::Window(window::Event::RedrawRequested(_)))
                || (drag.column.is_none()
                    && drag.resize.is_none()
                    && drag.endpoints.is_none()
                    && matches!(event, Event::Mouse(mouse::Event::CursorMoved { .. }))))
        {
            let hovered = cursor.position_in(bounds).and_then(|p| self.header_column(p, 0.0));
            if hovered != self.hovered_column {
                return Some(canvas::Action::publish(send(Action::HoverColumn(hovered))));
            }
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if !self.readonly => {
                let action = Action::OpenCells(hit()?, drag.pointer.or_else(|| cursor.position())?);
                drag.endpoints = None;
                return Some(canvas::Action::publish(send(action)).and_capture());
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                drag.shift = modifiers.shift();
            }
            Event::Window(window::Event::Unfocused) => {
                *drag = Drag::default();
                if self.header_end.is_some() && self.hovered_column.is_some() {
                    return Some(canvas::Action::publish(send(Action::HoverColumn(None))));
                }
                return Some(canvas::Action::request_redraw());
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                let cancel_drag = drag.column.take().is_some();
                let action = if self.header_end.is_some() && self.hovered_column.is_some() {
                    canvas::Action::publish(send(Action::HoverColumn(None)))
                } else if cancel_drag {
                    canvas::Action::request_redraw()
                } else {
                    return None;
                };
                return Some(if cancel_drag { action.and_capture() } else { action });
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) if drag.column.take().is_some() => {
                return Some(canvas::Action::request_redraw().and_capture());
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                drag.endpoints = None;
                drag.column = None;
                let point = cursor.position_in(bounds)?;
                drag.resize = self.resize(point);
                if drag.resize.is_some() {
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let Some(from) = self.header_column(point, HEADER_TOOL_WIDTH) {
                    drag.column =
                        Some(ColumnDrag { from, origin: point, moved: false, slot: None });
                    return Some(canvas::Action::request_redraw().and_capture());
                }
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
                let released = matches!(event, Event::Mouse(mouse::Event::ButtonReleased(_)));
                if let Some(mut column) = drag.column.take() {
                    let point = cursor.position_in(bounds);
                    self.update_column_drag(&mut column, point);
                    if !released {
                        drag.column = Some(column);
                    } else {
                        let from = column.from;
                        let action = if let Some(slot) = column.slot {
                            // Removing the source shifts insertion slots to its right.
                            let to = slot - u16::from(slot > from);
                            (from != to)
                                .then_some(Action::Structure(SheetEdit::MoveColumn { from, to }))
                        } else if !column.moved
                            && point.and_then(|p| self.header_column(p, HEADER_TOOL_WIDTH))
                                == Some(from)
                        {
                            self.header_end.map(|end| Action::SelectRange(from, end + from))
                        } else {
                            None
                        };
                        if let Some(action) = action {
                            return Some(canvas::Action::publish(send(action)).and_capture());
                        }
                    }
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let Some(mut resize) = drag.resize.take() {
                    if let Some(point) = cursor.land().position_from(bounds.position()) {
                        resize.update(point);
                    }
                    if matches!(event, Event::Mouse(mouse::Event::CursorMoved { .. })) {
                        drag.resize = Some(resize);
                    } else if resize.current != resize.size.round() as u16 {
                        let action = match resize.axis {
                            Axis::Column(c) => Action::ResizeColumn(c, resize.current),
                            Axis::Row(r) => Action::ResizeRow(r, resize.current),
                        };
                        return Some(canvas::Action::publish(send(action)).and_capture());
                    }
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                let (anchor, last) = drag.endpoints?;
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

    fn mouse_interaction(
        &self,
        drag: &Drag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if drag.column.is_some() {
            return mouse::Interaction::Grabbing;
        }
        match drag.resize.or_else(|| self.resize(cursor.position_in(bounds)?)).map(|r| r.axis) {
            Some(Axis::Column(_)) => mouse::Interaction::ResizingHorizontally,
            Some(Axis::Row(_)) => mouse::Interaction::ResizingVertically,
            None if cursor
                .position_in(bounds)
                .and_then(|p| self.header_column(p, HEADER_TOOL_WIDTH))
                .is_some() =>
            {
                mouse::Interaction::Grab
            }
            None => mouse::Interaction::default(),
        }
    }

    fn draw(
        &self,
        drag: &Drag,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        if let Some(column) = &drag.column
            && column.moved
            && let Some(source) = self.xs.get(column.from as usize..column.from as usize + 2)
        {
            let mut frame = canvas::Frame::new(renderer, bounds.size());
            frame.fill_rectangle(
                Point::new(source[0], 0.0),
                Size::new(source[1] - source[0] - 1.0, HEIGHT),
                accent(theme).scale_alpha(0.2),
            );
            if let Some(edge) = column.slot.and_then(|slot| self.xs.get(slot as usize)) {
                frame.fill_rectangle(
                    Point::new(*edge - 1.0, 0.0),
                    Size::new(2.0, bounds.height),
                    accent(theme),
                );
            }
            return vec![frame.into_geometry()];
        }
        if let Some(resize) = drag.resize {
            let mut frame = canvas::Frame::new(renderer, bounds.size());
            let edge = resize.start + f32::from(resize.current);
            let (point, size) = match resize.axis {
                Axis::Column(_) => (Point::new(edge, 0.0), Size::new(2.0, bounds.height)),
                Axis::Row(_) => (Point::new(0.0, edge), Size::new(bounds.width, 2.0)),
            };
            frame.fill_rectangle(point, size, accent(theme));
            return vec![frame.into_geometry()];
        }
        let Some(columns) = &self.columns else { return vec![] };
        if self.selected.is_empty() {
            return vec![];
        }
        let x = self.xs[*columns.start() as usize];
        let y = self.ys[self.selected.start];
        let width = self.xs[*columns.end() as usize + 1] - x - 1.0;
        let height = self.ys[self.selected.end] - y - 1.0;
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.stroke_rectangle(
            Point::new(x + 1.0, y + 1.0),
            Size::new(width - 2.0, height - 2.0),
            canvas::Stroke::default().with_width(2.0).with_color(accent(theme)),
        );
        vec![frame.into_geometry()]
    }
}

use std::cell::RefCell;

use iced::mouse::{self, Button, Cursor, Interaction, ScrollDelta};
use iced::widget::canvas::{self, Action, Frame, Geometry, Program};
use iced::widget::image::Handle;
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector, window};
use tiny_skia::{Paint, PathBuilder, Pixmap, Stroke, StrokeDash, Transform};

use super::layer::{Layer, expand};
use super::{Change, Edit, Editor, GestureEdit, Shape, Tool, Zoom};

pub(crate) fn view<'a>(
    editor: &'a Editor,
    image: &'a Handle,
    size: (u32, u32),
    zoom: Zoom,
    image_id: u64,
) -> Element<'a, Edit> {
    canvas::Canvas::new(EditorCanvas { editor, image, size, zoom, image_id })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

struct EditorCanvas<'a> {
    editor: &'a Editor,
    image: &'a Handle,
    size: (u32, u32),
    zoom: Zoom,
    image_id: u64,
}

#[derive(Default)]
struct CanvasState {
    image_id: Option<u64>,
    zoom: Option<Zoom>,
    fit_percent: Option<u16>,
    pan: Vector,
    gesture: Option<Gesture>,
    gesture_id: u64,
    revision_at_press: u64,
    overlay: RefCell<Option<Overlay>>,
}

#[derive(Debug)]
enum Gesture {
    Pan { button: Button, origin: Point, initial: Vector },
    Move { index: usize, origin: Point, delta: Vector },
    Pen { points: Vec<Point>, width: f32, color: Color },
    Shape { shape: Shape, origin: Point, end: Point, width: f32, color: Color },
    Erase { previous: Point, indices: Vec<usize> },
}

impl Gesture {
    fn pending_layer(&self) -> Option<Layer> {
        match self {
            Self::Pen { points, width, color } => Layer::pen(points, *width, *color),
            Self::Shape { shape, origin, end, width, color } if origin != end => {
                Some(Layer::shape(*shape, *origin, *end, *width, *color))
            }
            _ => None,
        }
    }

    fn button(&self) -> Button {
        match self {
            Self::Pan { button, .. } => *button,
            _ => Button::Left,
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq)]
struct Viewport {
    area: Rectangle,
    image: Rectangle,
    scale: f32,
    fit_percent: u16,
    pan_limit: Vector,
}

impl Viewport {
    fn new(bounds: Rectangle, size: (u32, u32), zoom: Zoom, pan: Vector) -> Option<Self> {
        if bounds.width < 1.0 || bounds.height < 1.0 || size.0 == 0 || size.1 == 0 {
            return None;
        }
        let width = size.0 as f32;
        let height = size.1 as f32;
        let fit = (bounds.width / width).min(bounds.height / height).min(1.0);
        let scale = match zoom {
            Zoom::Fit => fit,
            Zoom::Percent(percent) => f32::from(percent.clamp(1, 400)) / 100.0,
        };
        let area = Rectangle::new(Point::ORIGIN, bounds.size());
        let image_size = Size::new(width * scale, height * scale);
        let pan_limit = Vector::new(
            ((image_size.width - area.width) / 2.0).max(0.0),
            ((image_size.height - area.height) / 2.0).max(0.0),
        );
        let pan = clamp_pan(pan, pan_limit);
        let image = Rectangle::new(
            Point::new(
                (area.width - image_size.width) / 2.0 + pan.x,
                (area.height - image_size.height) / 2.0 + pan.y,
            ),
            image_size,
        );
        Some(Self {
            area,
            image,
            scale,
            fit_percent: (fit * 100.0).round().max(1.0) as u16,
            pan_limit,
        })
    }

    fn image_point(self, screen: Point) -> Point {
        Point::new(
            (screen.x - self.image.x).clamp(0.0, self.image.width) / self.scale,
            (screen.y - self.image.y).clamp(0.0, self.image.height) / self.scale,
        )
    }

    fn screen_rect(self, rect: Rectangle) -> Rectangle {
        Rectangle::new(
            Point::new(self.image.x + rect.x * self.scale, self.image.y + rect.y * self.scale),
            Size::new(rect.width * self.scale, rect.height * self.scale),
        )
    }

    fn can_pan(self) -> bool {
        self.pan_limit != Vector::ZERO
    }
}

fn clamp_pan(pan: Vector, limit: Vector) -> Vector {
    Vector::new(pan.x.clamp(-limit.x, limit.x), pan.y.clamp(-limit.y, limit.y))
}

#[derive(Clone, PartialEq)]
struct OverlayKey {
    image_id: u64,
    viewport: Viewport,
    revision: u64,
    draft: u64,
    selection: Option<usize>,
    gesture: u64,
    tool: Tool,
}

struct Overlay {
    key: OverlayKey,
    pixels: Option<(Handle, Rectangle)>,
}

impl Program<Edit> for EditorCanvas<'_> {
    type State = CanvasState;

    fn update(
        &self,
        state: &mut CanvasState,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Option<Action<Edit>> {
        if state.image_id != Some(self.image_id) {
            *state = CanvasState { image_id: Some(self.image_id), ..CanvasState::default() };
        }
        if state.zoom != Some(self.zoom) {
            state.zoom = Some(self.zoom);
            state.pan = Vector::ZERO;
            state.gesture = None;
            state.gesture_id += 1;
        }
        if state.gesture.is_some() && state.revision_at_press != self.editor.current.id {
            state.gesture = None;
            state.gesture_id += 1;
        }
        let viewport = Viewport::new(bounds, self.size, self.zoom, state.pan)?;
        if matches!(event, iced::Event::Window(window::Event::RedrawRequested(_)))
            && state.fit_percent != Some(viewport.fit_percent)
        {
            state.fit_percent = Some(viewport.fit_percent);
            return Some(Action::publish(Edit::FitPercent {
                image_id: self.image_id,
                percent: viewport.fit_percent,
            }));
        }
        if matches!(event, iced::Event::Window(window::Event::Unfocused))
            && state.gesture.take().is_some()
        {
            state.gesture_id += 1;
            return Some(Action::request_redraw());
        }
        let iced::Event::Mouse(event) = event else { return None };
        let position = cursor.position().map(|point| point - Vector::new(bounds.x, bounds.y));
        match *event {
            mouse::Event::ButtonPressed(button) => {
                let position = position.filter(|point| viewport.area.contains(*point))?;
                self.press(state, viewport, button, position)
            }
            mouse::Event::CursorMoved { position } if state.gesture.is_some() => {
                let position = position - Vector::new(bounds.x, bounds.y);
                self.drag(state, viewport, position);
                state.gesture_id += 1;
                Some(Action::request_redraw().and_capture())
            }
            mouse::Event::ButtonReleased(button)
                if state.gesture.as_ref().is_some_and(|gesture| gesture.button() == button) =>
            {
                if let Some(position) = position {
                    self.drag(state, viewport, position);
                }
                let gesture = state.gesture.take()?;
                state.gesture_id += 1;
                Some(self.release(gesture, viewport))
            }
            mouse::Event::WheelScrolled { delta }
                if position.is_some_and(|point| viewport.area.contains(point)) =>
            {
                if viewport.can_pan() && state.gesture.is_none() {
                    let delta = match delta {
                        ScrollDelta::Lines { x, y } => Vector::new(x, y) * 32.0,
                        ScrollDelta::Pixels { x, y } => Vector::new(x, y),
                    };
                    state.pan = clamp_pan(state.pan + delta, viewport.pan_limit);
                    return Some(Action::request_redraw().and_capture());
                }
                Some(Action::capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &CanvasState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: Cursor,
    ) -> Vec<Geometry> {
        let same_view = state.image_id == Some(self.image_id) && state.zoom == Some(self.zoom);
        let pan = if same_view { state.pan } else { Vector::ZERO };
        let Some(viewport) = Viewport::new(bounds, self.size, self.zoom, pan) else {
            return Vec::new();
        };
        let key = OverlayKey {
            image_id: self.image_id,
            viewport,
            revision: self.editor.current.id,
            draft: self.editor.draft_id,
            selection: self.editor.selection,
            gesture: state.gesture_id,
            tool: self.editor.tool,
        };

        let mut overlay = state.overlay.borrow_mut();
        if overlay.as_ref().is_none_or(|cached| cached.key != key) {
            let gesture = state
                .gesture
                .as_ref()
                .filter(|_| same_view && state.revision_at_press == self.editor.current.id);
            *overlay = Some(Overlay { key, pixels: self.render_overlay(viewport, gesture) });
        }
        let mut frame = Frame::new(renderer, bounds.size());
        frame.with_clip(viewport.area, |frame| {
            frame.draw_image(viewport.image, self.image);
            if let Some((handle, rect)) = overlay.as_ref().and_then(|cached| cached.pixels.as_ref())
            {
                frame.draw_image(*rect, handle);
            }
        });
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &CanvasState,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Interaction {
        let Some(viewport) = Viewport::new(bounds, self.size, self.zoom, state.pan) else {
            return Interaction::None;
        };
        let Some(position) = cursor.position_in(bounds) else { return Interaction::None };
        match state.gesture {
            Some(Gesture::Pan { .. }) => return Interaction::Grabbing,
            Some(Gesture::Move { .. }) => return Interaction::Move,
            _ => {}
        }
        if !viewport.image.contains(position) {
            return Interaction::None;
        }
        match self.editor.tool {
            Tool::Select
                if self
                    .editor
                    .hit(viewport.image_point(position), 5.0 / viewport.scale, &[], Tool::Select)
                    .is_some() =>
            {
                Interaction::Move
            }
            Tool::Select if viewport.can_pan() => Interaction::Grab,
            Tool::Select => Interaction::Idle,
            Tool::Text => Interaction::Text,
            _ => Interaction::Crosshair,
        }
    }
}

impl EditorCanvas<'_> {
    fn press(
        &self,
        state: &mut CanvasState,
        viewport: Viewport,
        button: Button,
        position: Point,
    ) -> Option<Action<Edit>> {
        if state.gesture.is_some() {
            return Some(Action::capture());
        }
        let tool = self.editor.tool;
        let point = viewport.image_point(position);
        let tolerance = 5.0 / viewport.scale;
        let can_draw = viewport.image.contains(position) && self.editor.draft.is_none();
        let pan = || Gesture::Pan { button, origin: position, initial: state.pan };
        let gesture = match button {
            Button::Middle | Button::Right if viewport.can_pan() => pan(),
            Button::Left if self.editor.draft.is_some() => return Some(Action::capture()),
            Button::Left if !can_draw => {
                if tool == Tool::Select {
                    return Some(publish(Change::Select(None)));
                }
                return Some(Action::capture());
            }
            Button::Left => {
                let width = (self.size.0.min(self.size.1) as f32 * 0.004).clamp(1.5, 18.0);
                let color = self.editor.color;
                match tool {
                    Tool::Select => match self.editor.hit(point, tolerance, &[], Tool::Select) {
                        Some(index) => Gesture::Move { index, origin: point, delta: Vector::ZERO },
                        None if viewport.can_pan() => pan(),
                        None => return Some(publish(Change::Select(None))),
                    },
                    Tool::Pen => Gesture::Pen { points: vec![point], width, color },
                    Tool::Shape(shape) => {
                        Gesture::Shape { shape, origin: point, end: point, width, color }
                    }
                    Tool::Eraser => Gesture::Erase {
                        previous: point,
                        indices: self
                            .editor
                            .hit(point, tolerance, &[], Tool::Eraser)
                            .into_iter()
                            .collect(),
                    },
                    Tool::Text => return Some(self.begin_text(point, tolerance)),
                }
            }
            _ => return None,
        };
        state.revision_at_press = self.editor.current.id;
        state.gesture = Some(gesture);
        state.gesture_id += 1;
        Some(Action::request_redraw().and_capture())
    }

    fn begin_text(&self, point: Point, tolerance: f32) -> Action<Edit> {
        let index = self.editor.hit(point, tolerance, &[], Tool::Text);
        let width = self.size.0 as f32;
        let height = self.size.1 as f32;
        let size = (width.min(height) * 0.045).clamp(10.0, 96.0);
        let origin = Point::new(
            point.x.min((width - 4.0 * size).max(0.0)),
            point.y.min((height - 1.5 * size).max(0.0)),
        );
        let wrap_width = (width - origin.x).min(1600.0);
        publish(Change::Text { index, origin, size, wrap_width })
    }

    fn drag(&self, state: &mut CanvasState, viewport: Viewport, position: Point) {
        let Some(gesture) = &mut state.gesture else { return };
        let point = viewport.image_point(position);
        match gesture {
            Gesture::Pan { origin, initial, .. } => {
                state.pan = clamp_pan(*initial + (position - *origin), viewport.pan_limit);
            }
            Gesture::Move { origin, delta, .. } => *delta = point - *origin,
            Gesture::Shape { end, .. } => *end = point,
            Gesture::Pen { points, .. } => {
                if points
                    .last()
                    .is_none_or(|previous| previous.distance(point) >= 0.75 / viewport.scale)
                {
                    points.push(point);
                }
            }
            Gesture::Erase { previous, indices } if *previous != point => {
                let distance = previous.distance(point);
                let steps = (distance * viewport.scale / 4.0).ceil() as u32;
                for step in 1..=steps {
                    let next = *previous + (point - *previous) * (step as f32 / steps as f32);
                    if let Some(index) =
                        self.editor.hit(next, 5.0 / viewport.scale, indices, Tool::Eraser)
                    {
                        indices.push(index);
                    }
                }
                *previous = point;
            }
            Gesture::Erase { .. } => {}
        }
    }

    fn release(&self, gesture: Gesture, viewport: Viewport) -> Action<Edit> {
        let change = match gesture {
            Gesture::Pan { button: Button::Left, .. } => Some(Change::Select(None)),
            Gesture::Pan { .. } => None,
            Gesture::Move { index, delta, .. } => Some(Change::Move { index, delta }),
            Gesture::Erase { indices, .. } => Some(Change::Erase(indices)),
            Gesture::Shape { origin, end, .. } if origin.distance(end) * viewport.scale < 2.0 => {
                None
            }
            _ => gesture.pending_layer().map(Change::Add),
        };
        change.map_or_else(|| Action::request_redraw().and_capture(), publish)
    }

    fn render_overlay(
        &self,
        viewport: Viewport,
        gesture: Option<&Gesture>,
    ) -> Option<(Handle, Rectangle)> {
        let draft = self.editor.draft.as_ref();
        let pending = gesture.and_then(Gesture::pending_layer);
        let moved = match gesture {
            Some(Gesture::Move { index, delta, .. }) => Some((*index, *delta)),
            _ => None,
        };
        let selected = moved.map(|(index, _)| index).or(self.editor.selection);
        let show_selection = draft.is_some() || self.editor.tool == Tool::Select;
        let mut layers = Vec::new();
        let mut selection_bounds = None;

        for (index, original) in self.editor.current.layers.iter().enumerate() {
            if let Some(Gesture::Erase { indices, .. }) = gesture
                && indices.contains(&index)
            {
                continue;
            }
            let layer = if let Some(draft) = draft.filter(|draft| draft.index == Some(index)) {
                let Some(preview) = &draft.preview else { continue };
                preview
            } else {
                original
            };
            let offset =
                moved.filter(|(moved, _)| *moved == index).map_or(Vector::ZERO, |(_, delta)| delta);
            layers.push((layer, offset));
            if selected == Some(index) && show_selection {
                selection_bounds = Some(layer.selection_bounds(offset));
            }
        }
        if let Some(layer) = &pending {
            layers.push((layer, Vector::ZERO));
        }
        if let Some(draft) = draft.filter(|draft| draft.index.is_none())
            && let Some(layer) = &draft.preview
        {
            layers.push((layer, Vector::ZERO));
            selection_bounds = Some(layer.selection_bounds(Vector::ZERO));
        }

        let layer_extent = layers
            .iter()
            .map(|(layer, offset)| layer.selection_bounds(*offset))
            .reduce(|extent, next| extent.union(&next))?;
        let area = expand(viewport.screen_rect(layer_extent), 7.0)
            .intersection(&viewport.image)?
            .intersection(&viewport.area)?;

        // Rasterize the visible annotations at display resolution. The base image uses
        // its own texture and never needs to be recomposited during a pointer gesture.
        let ratio = (2400.0 / area.width.max(area.height)).min(1.0);
        let width = (area.width * ratio).ceil() as u32;
        let height = (area.height * ratio).ceil() as u32;
        let mut bitmap = Pixmap::new(width, height)?;
        let sx = width as f32 / area.width;
        let sy = height as f32 / area.height;
        let image_transform = Transform::from_row(
            viewport.scale * sx,
            0.0,
            0.0,
            viewport.scale * sy,
            (viewport.image.x - area.x) * sx,
            (viewport.image.y - area.y) * sy,
        );
        for (layer, offset) in layers {
            layer.draw_with_offset(&mut bitmap, image_transform, offset);
        }
        if let Some(rect) = selection_bounds {
            let mut screen_rect = viewport.screen_rect(rect);
            screen_rect.x -= area.x;
            screen_rect.y -= area.y;
            draw_selection(&mut bitmap, expand(screen_rect, 4.0), Transform::from_scale(sx, sy));
        }
        let mut pixels = bitmap.take();
        for pixel in pixels.chunks_exact_mut(4) {
            let alpha = u16::from(pixel[3]);
            if alpha > 0 && alpha < 255 {
                for component in &mut pixel[..3] {
                    *component = ((u16::from(*component) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
        Some((Handle::from_rgba(width, height, pixels), area))
    }
}

fn publish(change: Change) -> Action<Edit> {
    Action::publish(Edit::Gesture(GestureEdit(change))).and_capture()
}

fn draw_selection(bitmap: &mut Pixmap, bounds: Rectangle, transform: Transform) {
    let Some(rect) = tiny_skia::Rect::from_xywh(bounds.x, bounds.y, bounds.width, bounds.height)
    else {
        return;
    };
    let path = PathBuilder::from_rect(rect);
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.set_color_rgba8(15, 23, 42, 200);
    let outline = Stroke { width: 3.0, ..Default::default() };
    bitmap.stroke_path(&path, &paint, &outline, transform, None);
    paint.set_color_rgba8(160, 214, 255, 255);
    let dash =
        Stroke { width: 1.5, dash: StrokeDash::new(vec![4.0, 3.0], 0.0), ..Default::default() };
    bitmap.stroke_path(&path, &paint, &dash, transform, None);
}

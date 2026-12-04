use iced::advanced::widget::{Operation, Tree, operation, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer};
use iced::time::{Duration, Instant};
use iced::widget::scrollable::{AbsoluteOffset, Scrollable};
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, mouse, window,
};

const FRAME_INTERVAL: Duration = Duration::from_millis(16);
const EDGE_HEIGHT: f32 = 24.0;

pub(super) fn view<'a, Message: 'a>(
    diff: Scrollable<'a, Message>,
    dragging: bool,
) -> Element<'a, Message> {
    Element::new(DragScroll { diff, dragging })
}

struct DragScroll<'a, Message> {
    diff: Scrollable<'a, Message>,
    dragging: bool,
}

#[derive(Default)]
struct DragScrollState {
    last_frame: Option<Instant>,
}

impl<Message> Widget<Message, Theme, Renderer> for DragScroll<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<DragScrollState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(DragScrollState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.diff as &dyn Widget<Message, Theme, Renderer>)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.children[0].diff(&self.diff as &dyn Widget<Message, Theme, Renderer>);
    }

    fn size(&self) -> Size<Length> {
        self.diff.size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.diff.layout(&mut tree.children[0], renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        mut cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<DragScrollState>();
        let diff = &mut tree.children[0];
        let tracks_drag = matches!(
            event,
            Event::Mouse(mouse::Event::CursorMoved { .. })
                | Event::Window(window::Event::RedrawRequested(_))
        );
        let edge = if self.dragging && tracks_drag {
            cursor
                .position()
                .zip(layout.bounds().intersection(viewport))
                .and_then(|(point, bounds)| drag_edge(bounds, point))
        } else {
            None
        };

        if let Some((point, delta)) = edge {
            // Rows keep extending the selection as they move under a stationary pointer.
            cursor = mouse::Cursor::Available(point);
            if let Event::Window(window::Event::RedrawRequested(now)) = event {
                let next_frame = state.last_frame.map(|previous| previous + FRAME_INTERVAL);
                if let Some(next_frame) = next_frame.filter(|next| now < next) {
                    shell.request_redraw_at(next_frame);
                } else {
                    state.last_frame = Some(*now);
                    let mut step = ScrollStep { delta, can_continue: false };
                    self.diff.operate(diff, layout, renderer, &mut step);
                    if step.can_continue {
                        shell.request_redraw_at(*now + FRAME_INTERVAL);
                    }
                }
            } else {
                shell.request_redraw();
            }
        } else if !self.dragging || tracks_drag {
            state.last_frame = None;
        }

        self.diff.update(diff, event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.diff.operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.diff.draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.diff.mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        self.diff.overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

fn drag_edge(bounds: Rectangle, point: Point) -> Option<(Point, f32)> {
    if point.x < bounds.x || point.x >= bounds.x + bounds.width || bounds.height <= 2.0 {
        return None;
    }

    let edge = EDGE_HEIGHT.min(bounds.height / 4.0);
    let bottom = bounds.y + bounds.height;
    let distance = if point.y < bounds.y + edge {
        point.y - bounds.y - edge
    } else if point.y > bottom - edge {
        point.y - bottom + edge
    } else {
        return None;
    };
    let point = Point::new(point.x, point.y.clamp(bounds.y + 1.0, bottom - 1.0));
    let pixels = (distance.abs() * 0.5).clamp(1.0, 20.0).copysign(distance);
    Some((point, pixels))
}

struct ScrollStep {
    delta: f32,
    can_continue: bool,
}

impl Operation for ScrollStep {
    fn traverse(&mut self, _: &mut dyn FnMut(&mut dyn Operation)) {}

    fn scrollable(
        &mut self,
        _: Option<&iced::widget::Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        state: &mut dyn operation::Scrollable,
    ) {
        let max = (content_bounds.height - bounds.height).max(0.0);
        let current = translation.y.clamp(0.0, max);
        let next = (current + self.delta).clamp(0.0, max);
        if max > 0.0 {
            state.scroll_to(AbsoluteOffset { x: None, y: Some(next) });
        }
        self.can_continue = next > 0.0 && next < max;
    }
}

#[cfg(test)]
#[path = "panel_drag_scroll_tests.rs"]
mod tests;

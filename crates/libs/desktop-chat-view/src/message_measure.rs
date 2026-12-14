use desktop_session::timeline_identity::ChatEntryTarget;
use iced::advanced::widget::Operation;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer, widget};
use iced::time::{Duration, Instant};
use iced::{Element, Event, Length, Rectangle, Size, Vector};
use std::any::Any;

#[derive(Debug, Clone, PartialEq)]
pub struct ChatMessageMeasurement {
    pub message_idx: usize,
    pub y: f32,
    pub height: f32,
    pub target: Option<ChatEntryTarget>,
}

#[derive(Debug)]
struct MeasuredChatMessageState {
    message_idx: usize,
    target: Option<ChatEntryTarget>,
}

pub struct MeasuredChatMessage<'a, Message, Theme, Renderer> {
    message_idx: usize,
    content: Element<'a, Message, Theme, Renderer>,
    target: Option<ChatEntryTarget>,
}

impl<'a, Message, Theme, Renderer> MeasuredChatMessage<'a, Message, Theme, Renderer> {
    pub fn new(
        message_idx: usize,
        content: impl Into<Element<'a, Message, Theme, Renderer>>,
    ) -> Self {
        Self { message_idx, content: content.into(), target: None }
    }

    pub fn with_target(mut self, target: Option<ChatEntryTarget>) -> Self {
        self.target = target;
        self
    }
}

impl<'a, Message, Theme, Renderer> From<MeasuredChatMessage<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: Clone + 'static,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(message: MeasuredChatMessage<'a, Message, Theme, Renderer>) -> Self {
        Element::new(message)
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for MeasuredChatMessage<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let mut state =
            MeasuredChatMessageState { message_idx: self.message_idx, target: self.target.clone() };
        operation.custom(None, layout.bounds(), &mut state);
        operation.traverse(&mut |operation| {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout,
                renderer,
                operation,
            );
        });
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if !rectangle_has_safe_text_coordinates(layout.bounds())
            || !rectangle_has_safe_text_coordinates(*viewport)
        {
            return;
        }

        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut widget::Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

const TEXT_COORDINATE_LIMIT: f32 = i32::MAX as f32 / 2.0;

fn text_coordinate_is_safe(value: f32) -> bool {
    value.is_finite() && value.abs() <= TEXT_COORDINATE_LIMIT
}

fn rectangle_has_safe_text_coordinates(bounds: Rectangle) -> bool {
    bounds.width >= 0.0
        && bounds.height >= 0.0
        && text_coordinate_is_safe(bounds.x)
        && text_coordinate_is_safe(bounds.y)
        && text_coordinate_is_safe(bounds.x + bounds.width)
        && text_coordinate_is_safe(bounds.y + bounds.height)
}

#[derive(Debug, Default)]
pub struct CollectVisibleChatMessageMeasurements {
    measurements: Vec<ChatMessageMeasurement>,
}

impl Operation<Vec<ChatMessageMeasurement>> for CollectVisibleChatMessageMeasurements {
    fn traverse(
        &mut self,
        operate: &mut dyn FnMut(&mut dyn Operation<Vec<ChatMessageMeasurement>>),
    ) {
        operate(self);
    }

    fn custom(&mut self, _id: Option<&widget::Id>, bounds: Rectangle, state: &mut dyn Any) {
        if let Some(state) = state.downcast_ref::<MeasuredChatMessageState>() {
            self.measurements.push(ChatMessageMeasurement {
                message_idx: state.message_idx,
                y: bounds.y,
                height: bounds.height.max(0.0),
                target: state.target.clone(),
            });
        }
    }

    fn finish(&self) -> iced::advanced::widget::operation::Outcome<Vec<ChatMessageMeasurement>> {
        iced::advanced::widget::operation::Outcome::Some(self.measurements.clone())
    }
}

pub fn collect_visible_chat_message_measurements() -> CollectVisibleChatMessageMeasurements {
    CollectVisibleChatMessageMeasurements::default()
}

// The anchor occupies only the file button's stack layer. Its overlay never
// contributes to the measured message height or the virtual scroll anchor.
pub(crate) struct ChangePreview<'a, M> {
    pub identity: (u64, String, String, u64),
    pub request: Option<M>,
    pub content: Option<Element<'a, M>>,
}

const PREVIEW_DELAY: Duration = Duration::from_secs(1);

struct PreviewHover {
    identity: (u64, String, String, u64),
    show_at: Option<Instant>,
    over: bool,
    over_content: bool,
}

fn preview_cursor_left(event: &Event) -> bool {
    matches!(
        event,
        Event::Mouse(mouse::Event::CursorLeft) | Event::Window(iced::window::Event::Unfocused)
    )
}

impl<M: Clone + 'static> Widget<M, iced::Theme, iced::Renderer> for ChangePreview<'_, M> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<PreviewHover>()
    }
    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(PreviewHover {
            identity: self.identity.clone(),
            show_at: None,
            over: false,
            over_content: false,
        })
    }
    fn children(&self) -> Vec<widget::Tree> {
        self.content.iter().map(widget::Tree::new).collect()
    }
    fn diff(&self, tree: &mut widget::Tree) {
        if tree.state.downcast_ref::<PreviewHover>().identity != self.identity {
            tree.state = self.state();
            tree.children = self.children();
            return;
        }
        if self.content.is_none() {
            let hover = tree.state.downcast_mut::<PreviewHover>();
            if hover.over_content {
                hover.over = false;
                hover.over_content = false;
            }
        }
        tree.diff_children(self.content.as_slice());
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(
        &mut self,
        _: &mut widget::Tree,
        _: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }
    fn draw(
        &self,
        _: &widget::Tree,
        _: &mut iced::Renderer,
        _: &iced::Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }
    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &iced::Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let hover = tree.state.downcast_mut::<PreviewHover>();
        let left = preview_cursor_left(event);
        if hover.over_content && !left {
            return;
        }
        let over = !left
            && !matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)))
            && cursor.is_over(layout.bounds())
            && cursor.is_over(*viewport);
        if !over {
            hover.show_at = None;
            if hover.over {
                hover.over = false;
                hover.over_content = false;
                shell.request_redraw();
            }
            return;
        }
        let Some(request) = &self.request else { return };
        if hover.over {
            return;
        }
        if matches!(event, Event::Mouse(mouse::Event::CursorMoved { .. })) {
            hover.show_at.get_or_insert_with(|| Instant::now() + PREVIEW_DELAY);
        }
        let Some(deadline) = hover.show_at else { return };
        if matches!(event, Event::Window(iced::window::Event::RedrawRequested(now)) if *now >= deadline)
        {
            hover.show_at = None;
            hover.over = true;
            shell.publish(request.clone());
            shell.request_redraw();
        } else {
            shell.request_redraw_at(deadline);
        }
    }
    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut widget::Tree,
        layout: Layout<'a>,
        _: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, M, iced::Theme, iced::Renderer>> {
        let hover = tree.state.downcast_mut::<PreviewHover>();
        let anchor = layout.bounds() + translation;
        if anchor.intersection(viewport).is_none() {
            hover.show_at = None;
            hover.over = false;
            hover.over_content = false;
        }
        if !hover.over {
            return None;
        }
        Some(overlay::Element::new(Box::new(PreviewOverlay {
            anchor,
            hover,
            content: self.content.as_mut()?,
            state: &mut tree.children[0],
        })))
    }
}

struct PreviewOverlay<'a, 'b, M> {
    anchor: Rectangle,
    hover: &'a mut PreviewHover,
    content: &'a mut Element<'b, M>,
    state: &'a mut widget::Tree,
}

impl<M: 'static> iced::advanced::Overlay<M, iced::Theme, iced::Renderer>
    for PreviewOverlay<'_, '_, M>
{
    fn layout(&mut self, renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        let above = self.anchor.y.max(0.0);
        let below = self.anchor.y + self.anchor.height;
        let available = above.max(bounds.height - below);
        let inset = (self.anchor.width * 0.045).min(32.0);
        let width = (self.anchor.width - 2.0 * inset).min(672.0).min(bounds.width);
        let limits = layout::Limits::new(Size::ZERO, Size::new(width, available));
        let node = self.content.as_widget_mut().layout(self.state, renderer, &limits);
        let x = (self.anchor.center_x() - node.size().width / 2.0)
            .clamp(0.0, (bounds.width - node.size().width).max(0.0));
        let y = if above >= node.size().height { above - node.size().height } else { below };
        node.move_to(iced::Point::new(x, y))
    }

    fn draw(
        &self,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        self.content.as_widget().draw(
            self.state,
            renderer,
            theme,
            style,
            layout,
            cursor,
            &layout.bounds(),
        );
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
    ) {
        let bounds = layout.bounds();
        let left = preview_cursor_left(event);
        self.hover.over_content = !left && cursor.is_over(bounds);
        if left || (!self.hover.over_content && !cursor.is_over(self.anchor)) {
            self.hover.over = false;
            shell.request_redraw();
            return;
        }
        self.content
            .as_widget_mut()
            .update(self.state, event, layout, cursor, renderer, clipboard, shell, &bounds);
        if self.hover.over_content && matches!(event, Event::Mouse(_)) {
            shell.capture_event();
        }
    }
}

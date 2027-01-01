use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer, widget};
use iced::{Element, Event, Length, Point, Rectangle, Size, Theme};

pub struct RightClickArea<'a, Message, ThemeT = Theme, RendererT = iced::Renderer> {
    content: Element<'a, Message, ThemeT, RendererT>,
    on_right_click: Box<dyn Fn(Point) -> Message + 'a>,
    on_child_right_click: Option<Box<dyn Fn() -> Message + 'a>>,
    consume_right_click: bool,
    use_global_position: bool,
}

#[derive(Default)]
struct RightClickAreaState {
    last_window_position: Option<Point>,
}

impl<'a, Message, ThemeT, RendererT> RightClickArea<'a, Message, ThemeT, RendererT> {
    pub fn new(
        content: Element<'a, Message, ThemeT, RendererT>,
        on_right_click: Box<dyn Fn(Point) -> Message + 'a>,
    ) -> Self {
        Self {
            content,
            on_right_click,
            on_child_right_click: None,
            consume_right_click: false,
            use_global_position: false,
        }
    }

    /// Activate the owner before dispatching a context menu from one of its children.
    pub fn on_child_right_click(mut self, activate: impl Fn() -> Message + 'a) -> Self {
        self.on_child_right_click = Some(Box::new(activate));
        self
    }

    pub fn preserve_on_right_click(mut self) -> Self {
        self.consume_right_click = true;
        self
    }

    pub fn use_global_position(mut self) -> Self {
        self.use_global_position = true;
        self
    }
}

impl<'a, Message, ThemeT, RendererT> Widget<Message, ThemeT, RendererT>
    for RightClickArea<'a, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
{
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<RightClickAreaState>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(RightClickAreaState::default())
    }

    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(&[&self.content]);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &RendererT,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &RendererT,
        operation: &mut dyn widget::Operation,
    ) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut RendererT,
        theme: &ThemeT,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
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

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &RendererT,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<RightClickAreaState>();
        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
            state.last_window_position = Some(*position);
        }

        let is_right_click_inside = if let Event::Mouse(mouse::Event::ButtonPressed(button)) = event
        {
            matches!(button, mouse::Button::Right)
                && cursor.is_over(layout.bounds())
                && cursor.is_over(*viewport)
        } else {
            false
        };

        if is_right_click_inside && shell.is_event_captured() {
            return;
        }

        if !(self.consume_right_click && is_right_click_inside) {
            let mut update = |shell: &mut Shell<'_, Message>| {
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
            };
            if is_right_click_inside && let Some(activate) = &self.on_child_right_click {
                let mut messages = Vec::new();
                let mut child = Shell::new(&mut messages);
                update(&mut child);
                if child.is_event_captured() {
                    shell.publish(activate());
                }
                shell.merge(child, std::convert::identity);
            } else {
                update(shell);
            }
        }

        // Only an unhandled press may open the enclosing menu.
        if is_right_click_inside
            && !shell.is_event_captured()
            && let Some(pos) = cursor.position()
        {
            let bounds = layout.bounds();
            let local = Point::new(pos.x - bounds.x, pos.y - bounds.y);
            let click_position = if self.use_global_position {
                state.last_window_position.unwrap_or(pos)
            } else {
                local
            };
            shell.publish((self.on_right_click)(click_position));
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &RendererT,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut widget::Tree,
        layout: Layout<'b>,
        renderer: &RendererT,
        viewport: &Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, ThemeT, RendererT>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message, ThemeT, RendererT> From<RightClickArea<'a, Message, ThemeT, RendererT>>
    for Element<'a, Message, ThemeT, RendererT>
where
    Message: 'a,
    ThemeT: 'a,
    RendererT: 'a + iced::advanced::Renderer,
{
    fn from(area: RightClickArea<'a, Message, ThemeT, RendererT>) -> Self {
        Element::new(area)
    }
}

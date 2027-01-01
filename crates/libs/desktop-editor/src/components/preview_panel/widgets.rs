use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer, widget};
use iced::{Element, Event, Length, Point, Rectangle, Size, Theme};
use iced::{Element as IcedElement, Renderer as IcedRenderer, Theme as IcedTheme};

pub struct PreviewOverlayHost<'a, Message, ThemeT = IcedTheme, RendererT = IcedRenderer> {
    content: IcedElement<'a, Message, ThemeT, RendererT>,
    overlay: IcedElement<'a, Message, ThemeT, RendererT>,
    show: bool,
    pos: Option<(f32, f32)>,
    on_close: Option<Message>,
}

#[derive(Default)]
pub struct DraggableAreaState {
    left_down_inside: bool,
    press_pos: Option<Point>,
    dragging_started: bool,
}

pub struct DraggableArea<'a, MessageT, ThemeT = Theme, RendererT = iced::Renderer> {
    content: Element<'a, MessageT, ThemeT, RendererT>,
    on_drag_start: MessageT,
    on_drag_end: MessageT,
    reorder: Option<TabReorder<'a, MessageT>>,
}

struct TabReorder<'a, M> {
    target: Box<dyn Fn(Rectangle, Point) -> Option<(usize, f32)> + 'a>,
    message: Box<dyn Fn(usize) -> M + 'a>,
}

impl<'a, MessageT, ThemeT, RendererT> DraggableArea<'a, MessageT, ThemeT, RendererT> {
    pub fn new(
        content: Element<'a, MessageT, ThemeT, RendererT>,
        on_drag_start: MessageT,
        on_drag_end: MessageT,
    ) -> Self {
        Self { content, on_drag_start, on_drag_end, reorder: None }
    }

    pub(super) fn reorder(
        mut self,
        target: impl Fn(Rectangle, Point) -> Option<(usize, f32)> + 'a,
        message: impl Fn(usize) -> MessageT + 'a,
    ) -> Self {
        self.reorder = Some(TabReorder { target: Box::new(target), message: Box::new(message) });
        self
    }
}

impl<'a, MessageT, ThemeT, RendererT> Widget<MessageT, ThemeT, RendererT>
    for DraggableArea<'a, MessageT, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
    MessageT: Clone,
{
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<DraggableAreaState>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(DraggableAreaState::default())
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
        if tree.state.downcast_ref::<DraggableAreaState>().dragging_started
            && let Some(reorder) = &self.reorder
            && let Some(point) = cursor.position()
            && let Some((_, x)) = (reorder.target)(layout.bounds(), point)
        {
            let bounds = Rectangle { x: x - 1.0, width: 2.0, ..layout.bounds() };
            renderer.fill_quad(renderer::Quad { bounds, ..Default::default() }, style.text_color);
        }
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &RendererT,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, MessageT>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<DraggableAreaState>();

        if let Event::Mouse(mouse::Event::ButtonPressed(button)) = event
            && matches!(button, mouse::Button::Left)
            && let Some(pos) = cursor.position()
            && layout.bounds().contains(pos)
        {
            state.left_down_inside = true;
            state.press_pos = Some(pos);
            state.dragging_started = false;
        }

        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event
            && state.left_down_inside
            && !state.dragging_started
            && let Some(anchor) = state.press_pos
        {
            let dx = position.x - anchor.x;
            let dy = position.y - anchor.y;
            let moved_enough = (dx * dx + dy * dy) >= 9.0;
            if moved_enough {
                state.dragging_started = true;
                shell.publish(self.on_drag_start.clone());
            }
        }

        if self.reorder.is_some() && state.dragging_started {
            match event {
                Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::ButtonReleased(_)) => {
                    shell.request_redraw();
                }
                Event::Window(iced::window::Event::Unfocused) => {
                    shell.publish(self.on_drag_end.clone());
                    *state = DraggableAreaState::default();
                    shell.request_redraw();
                }
                _ => {}
            }
        }

        let mut cursor = cursor;
        if let Event::Mouse(mouse::Event::ButtonReleased(button)) = event
            && matches!(button, mouse::Button::Left)
        {
            if state.dragging_started {
                shell.publish(self.on_drag_end.clone());
                if let Some(reorder) = &self.reorder {
                    if let Some(point) = cursor.position()
                        && let Some((to, _)) = (reorder.target)(layout.bounds(), point)
                    {
                        shell.publish((reorder.message)(to));
                    }
                    // Reset the pressed button without selecting or closing the dragged tab.
                    cursor = mouse::Cursor::Unavailable;
                }
            }
            state.left_down_inside = false;
            state.press_pos = None;
            state.dragging_started = false;
        }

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

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut widget::Tree,
        layout: Layout<'b>,
        renderer: &RendererT,
        viewport: &Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, MessageT, ThemeT, RendererT>> {
        if tree.state.downcast_ref::<DraggableAreaState>().dragging_started {
            return None;
        }
        self.content.as_widget_mut().overlay(
            &mut tree.children[0], layout, renderer, viewport, translation,
        )
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &RendererT,
    ) -> mouse::Interaction {
        if self.reorder.is_some() && tree.state.downcast_ref::<DraggableAreaState>().dragging_started {
            return mouse::Interaction::Grabbing;
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
}
impl<'a, Message, ThemeT, RendererT> PreviewOverlayHost<'a, Message, ThemeT, RendererT> {
    pub fn new(
        content: impl Into<IcedElement<'a, Message, ThemeT, RendererT>>,
        overlay: impl Into<IcedElement<'a, Message, ThemeT, RendererT>>,
    ) -> Self {
        Self {
            content: content.into(),
            overlay: overlay.into(),
            show: false,
            pos: None,
            on_close: None,
        }
    }
    pub fn show(mut self, show: bool) -> Self {
        self.show = show;
        self
    }
    pub fn pos(mut self, pos: Option<(f32, f32)>) -> Self {
        self.pos = pos;
        self
    }
    pub fn on_close(mut self, on_close: Message) -> Self {
        self.on_close = Some(on_close);
        self
    }
}
impl<Message: Clone, ThemeT, RendererT> Widget<Message, ThemeT, RendererT>
    for PreviewOverlayHost<'_, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
{
    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content), widget::Tree::new(&self.overlay)]
    }
    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(&[self.content.as_widget(), self.overlay.as_widget()]);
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
        let (content_tree, overlay_tree) = tree.children.split_at_mut(1);
        let content = self.content.as_widget_mut().overlay(
            &mut content_tree[0],
            layout,
            renderer,
            viewport,
            translation,
        );

        if !self.show {
            return content;
        }

        let preview_overlay =
            iced::advanced::overlay::Element::new(Box::new(PreviewOverlayElement {
                overlay: &mut self.overlay,
                tree: &mut overlay_tree[0],
                pos: self.pos,
                on_close: self.on_close.clone(),
            }));

        Some(
            iced::advanced::overlay::Group::with_children(
                content.into_iter().chain(std::iter::once(preview_overlay)).collect(),
            )
            .overlay(),
        )
    }
}
impl<'a, Message: Clone + 'static, ThemeT, RendererT> From<PreviewOverlayHost<'a, Message, ThemeT, RendererT>>
    for IcedElement<'a, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer + 'a,
    ThemeT: 'a,
{
    fn from(widget: PreviewOverlayHost<'a, Message, ThemeT, RendererT>) -> Self {
        IcedElement::new(widget)
    }
}
struct PreviewOverlayElement<'a, 'b, Message, ThemeT, RendererT> {
    overlay: &'b mut IcedElement<'a, Message, ThemeT, RendererT>,
    tree: &'b mut widget::Tree,
    pos: Option<(f32, f32)>,
    on_close: Option<Message>,
}
impl<Message: Clone, ThemeT, RendererT> iced::advanced::overlay::Overlay<Message, ThemeT, RendererT>
    for PreviewOverlayElement<'_, '_, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
{
    fn layout(&mut self, renderer: &RendererT, bounds: Size) -> layout::Node {
        let limits = layout::Limits::new(Size::ZERO, bounds);
        let node0 = self.overlay.as_widget_mut().layout(self.tree, renderer, &limits);
        let size = node0.size();
        let (mut x, mut y) = if let Some((mx, my)) = self.pos { (mx, my) } else { (0.0, 0.0) };
        x = x.clamp(0.0, (bounds.width - size.width).max(0.0));
        y = y.clamp(0.0, (bounds.height - size.height).max(0.0));

        node0.move_to(Point::new(x, y))
    }
    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &RendererT,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        if let Event::Mouse(mouse::Event::ButtonPressed(_)) = event
            && let Some(pos) = cursor.position()
        {
            let bounds = layout.bounds();
            if !bounds.contains(pos)
                && let Some(on_close) = &self.on_close
            {
                shell.publish(on_close.clone());
            }
        }
        self.overlay.as_widget_mut().update(
            self.tree,
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            &layout.bounds(),
        );
        if matches!(event, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)))
            && cursor.is_over(layout.bounds())
        {
            shell.capture_event();
        }
    }
    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &RendererT,
    ) -> mouse::Interaction {
        self.overlay.as_widget().mouse_interaction(
            self.tree,
            layout,
            cursor,
            &layout.bounds(),
            renderer,
        )
    }
    fn draw(
        &self,
        renderer: &mut RendererT,
        theme: &ThemeT,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        self.overlay.as_widget().draw(
            self.tree,
            renderer,
            theme,
            defaults,
            layout,
            cursor,
            &layout.bounds(),
        );
    }
}

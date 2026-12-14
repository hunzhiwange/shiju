use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer, widget};
use iced::{Element, Length};
use iced::{Event, Point, Rectangle, Size, Theme, Vector, keyboard};

pub(super) fn side_overlay_max_width(
    bounds: Size,
    position: Point,
    target_bounds: Rectangle,
    gap: f32,
    snap_within_viewport: bool,
) -> f32 {
    let space_right = bounds.width - (position.x + target_bounds.width + gap);
    let space_left = position.x - gap;

    if snap_within_viewport { space_right.max(space_left).max(0.0) } else { bounds.width }
}

pub(super) fn compute_side_overlay_position(
    position: Point,
    target_bounds: Rectangle,
    viewport: Rectangle,
    overlay_size: Size,
    gap: f32,
    min_x: f32,
    min_y: f32,
    snap_within_viewport: bool,
    align_y_start: bool,
) -> Point {
    let space_right = viewport.width - (position.x + target_bounds.width + gap);
    let space_left = position.x - gap;
    let right_x = position.x + target_bounds.width + gap;
    let left_x = position.x - gap - overlay_size.width;
    let prefer_right = space_right >= overlay_size.width || space_right >= space_left;

    let mut x = if prefer_right { right_x } else { left_x };
    let mut y = if align_y_start { min_y } else { position.y.max(min_y) };

    if snap_within_viewport {
        let max_x = (viewport.width - overlay_size.width).max(min_x);
        x = x.clamp(min_x, max_x);

        let max_y = (viewport.height - overlay_size.height).max(min_y);
        y = y.clamp(min_y, max_y);
    }

    Point::new(x, y)
}

fn side_overlay_hover_contains(
    target_bounds: Rectangle,
    overlay_bounds: Rectangle,
    position: Point,
) -> bool {
    if target_bounds.contains(position) || overlay_bounds.contains(position) {
        return true;
    }

    let overlap_top = target_bounds.y.max(overlay_bounds.y);
    let overlap_bottom =
        (target_bounds.y + target_bounds.height).min(overlay_bounds.y + overlay_bounds.height);
    if position.y < overlap_top || position.y > overlap_bottom {
        return false;
    }

    let target_right = target_bounds.x + target_bounds.width;
    let overlay_right = overlay_bounds.x + overlay_bounds.width;
    (target_right <= overlay_bounds.x
        && position.x >= target_right
        && position.x <= overlay_bounds.x)
        || (overlay_right <= target_bounds.x
            && position.x >= overlay_right
            && position.x <= target_bounds.x)
}

pub struct SideOverlay<'a, Message, ThemeT = Theme, RendererT = iced::Renderer> {
    content: Element<'a, Message, ThemeT, RendererT>,
    overlay: Element<'a, Message, ThemeT, RendererT>,
    show: bool,
    gap: f32,
    min_x: f32,
    min_y: f32,
    snap_within_viewport: bool,
    align_y_start: bool,
    on_close: Option<Message>,
    on_mouse_exit: Option<Message>,
    trigger: Trigger,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Trigger {
    External,
    Click,
    Hover,
    InteractiveHover,
    HoverAndClick,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum HoverState {
    #[default]
    Closed,
    Hovered,
    Pinned,
    Tooltip,
}

impl<'a, Message, ThemeT, RendererT> SideOverlay<'a, Message, ThemeT, RendererT> {
    pub fn new(
        content: impl Into<Element<'a, Message, ThemeT, RendererT>>,
        overlay: impl Into<Element<'a, Message, ThemeT, RendererT>>,
    ) -> Self {
        Self {
            content: content.into(),
            overlay: overlay.into(),
            show: false,
            gap: 0.0,
            min_x: 0.0,
            min_y: 0.0,
            snap_within_viewport: true,
            align_y_start: false,
            on_close: None,
            on_mouse_exit: None,
            trigger: Trigger::External,
        }
    }

    pub fn show(mut self, show: bool) -> Self {
        self.show = show;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    pub fn min_y(mut self, min_y: f32) -> Self {
        self.min_y = min_y;
        self
    }

    pub fn min_x(mut self, min_x: f32) -> Self {
        self.min_x = min_x;
        self
    }

    pub fn align_y_start(mut self, align: bool) -> Self {
        self.align_y_start = align;
        self
    }

    pub fn on_close(mut self, msg: Message) -> Self {
        self.on_close = Some(msg);
        self
    }

    pub fn on_mouse_exit(mut self, msg: Message) -> Self {
        self.on_mouse_exit = Some(msg);
        self
    }

    pub fn hover_and_click(mut self) -> Self {
        self.trigger = Trigger::HoverAndClick;
        self
    }

    pub fn interactive_hover(mut self) -> Self {
        self.trigger = Trigger::InteractiveHover;
        self
    }

    pub fn hover_only(mut self) -> Self {
        self.trigger = Trigger::Hover;
        self
    }

    pub fn click_only(mut self) -> Self {
        self.trigger = Trigger::Click;
        self
    }

    pub fn snap_within_viewport(mut self, snap: bool) -> Self {
        self.snap_within_viewport = snap;
        self
    }
}

impl<Message, ThemeT, RendererT> Widget<Message, ThemeT, RendererT>
    for SideOverlay<'_, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
    Message: Clone,
{
    fn tag(&self) -> widget::tree::Tag {
        if self.trigger != Trigger::External {
            widget::tree::Tag::of::<HoverState>()
        } else {
            widget::tree::Tag::stateless()
        }
    }

    fn state(&self) -> widget::tree::State {
        if self.trigger != Trigger::External {
            widget::tree::State::new(HoverState::default())
        } else {
            widget::tree::State::None
        }
    }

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

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &RendererT,
        operation: &mut dyn widget::Operation,
    ) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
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
        if self.trigger != Trigger::External
            && cursor.is_over(*viewport)
            && cursor.is_over(layout.bounds())
        {
            let hover = tree.state.downcast_mut::<HoverState>();
            let next = match event {
                Event::Mouse(mouse::Event::CursorMoved { .. })
                | Event::Window(iced::window::Event::RedrawRequested(_))
                    if self.trigger == Trigger::Hover =>
                {
                    HoverState::Tooltip
                }
                Event::Mouse(mouse::Event::CursorMoved { .. })
                    if matches!(
                        self.trigger,
                        Trigger::InteractiveHover | Trigger::HoverAndClick
                    ) && *hover == HoverState::Closed =>
                {
                    HoverState::Hovered
                }
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                    if matches!(self.trigger, Trigger::Click | Trigger::HoverAndClick) =>
                {
                    shell.capture_event();
                    if *hover == HoverState::Pinned {
                        HoverState::Closed
                    } else {
                        HoverState::Pinned
                    }
                }
                _ => *hover,
            };
            if next != *hover {
                *hover = next;
                if next == HoverState::Closed {
                    tree.children[1] = widget::Tree::new(&self.overlay);
                }
                shell.invalidate_layout();
                shell.request_redraw();
            }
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
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, ThemeT, RendererT>> {
        let mut children = tree.children.iter_mut();

        let content = self.content.as_widget_mut().overlay(
            children.next().unwrap(),
            layout,
            renderer,
            viewport,
            translation,
        );

        let position = layout.position() + translation;
        let target = Rectangle::new(position, layout.bounds().size());
        let visible_target = target.intersection(viewport);
        let mut hover =
            (self.trigger != Trigger::External).then(|| tree.state.downcast_mut::<HoverState>());
        let overlay_tree = children.next().unwrap();
        if let Some(hover) = &mut hover
            && **hover != HoverState::Closed
            && visible_target.is_none()
        {
            **hover = HoverState::Closed;
            *overlay_tree = widget::Tree::new(&self.overlay);
        }
        let side = if self.show || hover.as_ref().is_some_and(|hover| **hover != HoverState::Closed)
        {
            let target = if self.trigger == Trigger::Hover {
                visible_target.unwrap_or(target)
            } else {
                target
            };
            Some(overlay::Element::new(Box::new(SideOverlayElement {
                position: target.position(),
                target_bounds: target,
                gap: self.gap,
                min_x: self.min_x,
                min_y: self.min_y,
                snap_within_viewport: self.snap_within_viewport,
                align_y_start: self.align_y_start,
                overlay: &mut self.overlay,
                tree: overlay_tree,
                on_close: self.on_close.clone(),
                on_mouse_exit: self.on_mouse_exit.clone(),
                hover,
            })))
        } else {
            None
        };

        if content.is_some() || side.is_some() {
            Some(overlay::Group::with_children(content.into_iter().chain(side).collect()).overlay())
        } else {
            None
        }
    }
}

impl<'a, Message, ThemeT, RendererT> From<SideOverlay<'a, Message, ThemeT, RendererT>>
    for Element<'a, Message, ThemeT, RendererT>
where
    Message: 'a + Clone,
    RendererT: iced::advanced::Renderer + 'a,
    ThemeT: 'a,
{
    fn from(widget: SideOverlay<'a, Message, ThemeT, RendererT>) -> Self {
        Element::new(widget)
    }
}

struct SideOverlayElement<'a, 'b, Message, ThemeT, RendererT> {
    position: Point,
    target_bounds: Rectangle,
    gap: f32,
    min_x: f32,
    min_y: f32,
    snap_within_viewport: bool,
    align_y_start: bool,
    overlay: &'b mut Element<'a, Message, ThemeT, RendererT>,
    tree: &'b mut widget::Tree,
    on_close: Option<Message>,
    on_mouse_exit: Option<Message>,
    hover: Option<&'b mut HoverState>,
}

impl<Message, ThemeT, RendererT> overlay::Overlay<Message, ThemeT, RendererT>
    for SideOverlayElement<'_, '_, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
    Message: Clone,
{
    fn layout(&mut self, renderer: &RendererT, bounds: Size) -> layout::Node {
        let viewport = Rectangle::with_size(bounds);

        let max_w = side_overlay_max_width(
            bounds,
            self.position,
            self.target_bounds,
            self.gap,
            self.snap_within_viewport,
        );

        let node = self.overlay.as_widget_mut().layout(
            self.tree,
            renderer,
            &layout::Limits::new(Size::ZERO, Size::new(max_w, viewport.height)),
        );

        let size = node.size();

        let position = compute_side_overlay_position(
            self.position,
            self.target_bounds,
            viewport,
            size,
            self.gap,
            self.min_x,
            self.min_y,
            self.snap_within_viewport,
            self.align_y_start,
        );

        node.move_to(position)
    }

    fn overlay<'a>(
        &'a mut self,
        layout: Layout<'a>,
        renderer: &RendererT,
    ) -> Option<overlay::Element<'a, Message, ThemeT, RendererT>> {
        self.overlay.as_widget_mut().overlay(
            self.tree,
            layout,
            renderer,
            &layout.bounds(),
            Vector::ZERO,
        )
    }

    fn operate(
        &mut self,
        layout: Layout<'_>,
        renderer: &RendererT,
        operation: &mut dyn widget::Operation,
    ) {
        self.overlay.as_widget_mut().operate(self.tree, layout, renderer, operation);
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
        let bounds = layout.bounds();
        let target_bounds = Rectangle {
            x: self.position.x,
            y: self.position.y,
            width: self.target_bounds.width,
            height: self.target_bounds.height,
        };

        if let Some(hover) = &mut self.hover
            && **hover == HoverState::Tooltip
        {
            let left_trigger = match event {
                Event::Mouse(mouse::Event::CursorLeft | mouse::Event::WheelScrolled { .. })
                | Event::Window(iced::window::Event::Unfocused) => true,
                Event::Mouse(_) | Event::Window(iced::window::Event::RedrawRequested(_)) => {
                    !cursor.is_over(target_bounds)
                }
                _ => false,
            };
            if left_trigger {
                **hover = HoverState::Closed;
                shell.invalidate_layout();
                shell.request_redraw();
            }
            return;
        }

        let pointer_exited = match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                !side_overlay_hover_contains(target_bounds, bounds, *position)
            }
            Event::Mouse(mouse::Event::CursorLeft) => true,
            _ => false,
        };
        if pointer_exited && let Some(on_mouse_exit) = &self.on_mouse_exit {
            shell.publish(on_mouse_exit.clone());
        }
        if let Some(hover) = &mut self.hover {
            let left_press =
                matches!(event, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)));
            let escape = matches!(
                event,
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                })
            );
            let scrolling_outside =
                matches!(event, Event::Mouse(mouse::Event::WheelScrolled { .. }))
                    && !cursor.is_over(bounds);
            let click_outside = left_press
                && cursor.position().is_some()
                && !cursor.is_over(bounds)
                && !cursor.is_over(target_bounds);
            if (**hover == HoverState::Hovered && (pointer_exited || scrolling_outside))
                || escape
                || click_outside
                || matches!(event, Event::Window(iced::window::Event::Unfocused))
            {
                **hover = HoverState::Closed;
                *self.tree = widget::Tree::new(&*self.overlay);
                shell.invalidate_layout();
                shell.request_redraw();
                if escape {
                    shell.capture_event();
                }
                return;
            }
            if matches!(
                event,
                Event::Mouse(mouse::Event::ButtonPressed(
                    mouse::Button::Left | mouse::Button::Right
                ))
            ) && cursor.is_over(bounds)
            {
                **hover = HoverState::Pinned;
            }
        }

        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && let Some(on_close) = &self.on_close
            && let Some(cursor_position) = cursor.position()
            && !target_bounds.contains(cursor_position)
        {
            if !bounds.contains(cursor_position) {
                shell.publish(on_close.clone());
                shell.capture_event();
            }
        }

        self.overlay
            .as_widget_mut()
            .update(self.tree, event, layout, cursor, renderer, clipboard, shell, &bounds);

        if matches!(event, Event::Mouse(_))
            && let Some(cursor_position) = cursor.position()
            && bounds.contains(cursor_position)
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
        let bounds = layout.bounds();
        if self.hover.as_deref() == Some(&HoverState::Tooltip) || !cursor.is_over(bounds) {
            return mouse::Interaction::None;
        }
        let interaction =
            self.overlay.as_widget().mouse_interaction(self.tree, layout, cursor, &bounds, renderer);
        if interaction == mouse::Interaction::None { mouse::Interaction::Idle } else { interaction }
    }

    fn draw(
        &self,
        renderer: &mut RendererT,
        theme: &ThemeT,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        let bounds = layout.bounds();

        self.overlay
            .as_widget()
            .draw(self.tree, renderer, theme, defaults, layout, cursor, &bounds);
    }
}

#[cfg(test)]
#[path = "side_tests.rs"]
mod tests;

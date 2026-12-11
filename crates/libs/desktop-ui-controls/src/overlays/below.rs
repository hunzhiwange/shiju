use super::nested::NestedOverlay;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer, widget};
use iced::keyboard::Key;
use iced::{Element, Length};
use iced::{Event, Point, Rectangle, Size, Theme, Vector};

type KeyHandler<'a, Message> = dyn Fn(&Key) -> Option<Message> + 'a;

fn available_space_below(target_bounds: Rectangle, viewport: Rectangle, gap: f32) -> f32 {
    (viewport.y + viewport.height) - (target_bounds.y + target_bounds.height + gap)
}

fn available_space_above(target_bounds: Rectangle, viewport: Rectangle, gap: f32) -> f32 {
    target_bounds.y - viewport.y - gap
}

fn should_place_overlay_above(
    target_bounds: Rectangle,
    viewport: Rectangle,
    overlay_height: f32,
    gap: f32,
) -> bool {
    let space_below = available_space_below(target_bounds, viewport, gap);
    let space_above = available_space_above(target_bounds, viewport, gap);

    overlay_height > space_below && space_above > space_below
}

fn compute_overlay_position(
    target_bounds: Rectangle,
    viewport: Rectangle,
    overlay_size: Size,
    gap: f32,
    snap_within_viewport: bool,
    place_above: bool,
) -> Point {
    let mut x = target_bounds.x;
    let below_y = target_bounds.y + target_bounds.height + gap;
    let above_y = target_bounds.y - overlay_size.height - gap;
    let mut y = if place_above { above_y } else { below_y };

    if snap_within_viewport {
        let min_x = viewport.x;
        let max_x = (viewport.x + viewport.width - overlay_size.width).max(viewport.x);
        let min_y = viewport.y;
        let max_y = (viewport.y + viewport.height - overlay_size.height).max(viewport.y);

        x = x.clamp(min_x, max_x);
        y = y.clamp(min_y, max_y);
    }

    Point::new(x, y)
}

fn layout_with_backdrop(viewport: Rectangle, overlay_node: layout::Node) -> layout::Node {
    layout::Node::with_children(viewport.size(), vec![overlay_node]).move_to(viewport.position())
}

pub struct BelowOverlay<'a, Message, ThemeT = Theme, RendererT = iced::Renderer> {
    content: Element<'a, Message, ThemeT, RendererT>,
    overlay: Element<'a, Message, ThemeT, RendererT>,
    show: bool,
    toggle_on_click: bool,
    gap: f32,
    snap_within_viewport: bool,
    use_window_bounds: bool,
    on_close: Option<Message>,
    on_mouse_exit: Option<Message>,
    capture_outside_click: bool,
    capture_keyboard: bool,
    dismiss_on_escape: bool,
    align_right: bool,
    prefer_above: bool,
    key_handler: Option<Box<KeyHandler<'a, Message>>>,
}

impl<'a, Message, ThemeT, RendererT> BelowOverlay<'a, Message, ThemeT, RendererT> {
    pub fn new(
        content: impl Into<Element<'a, Message, ThemeT, RendererT>>,
        overlay: impl Into<Element<'a, Message, ThemeT, RendererT>>,
    ) -> Self {
        Self {
            content: content.into(),
            overlay: overlay.into(),
            show: false,
            toggle_on_click: false,
            gap: 0.0,
            snap_within_viewport: true,
            use_window_bounds: false,
            on_close: None,
            on_mouse_exit: None,
            capture_outside_click: true,
            capture_keyboard: false,
            dismiss_on_escape: false,
            align_right: false,
            prefer_above: false,
            key_handler: None,
        }
    }

    pub fn show(mut self, show: bool) -> Self {
        self.show = show;
        self
    }

    /// Let the anchor control the popup locally and dismiss it after a menu action.
    pub fn toggle_on_click(mut self) -> Self {
        self.toggle_on_click = true;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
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

    pub fn dismiss_on_escape(mut self) -> Self {
        self.dismiss_on_escape = true;
        self
    }

    /// Keep keyboard input inside the popup while it is open.
    pub fn capture_keyboard(mut self) -> Self {
        self.capture_keyboard = true;
        self
    }

    /// Consume a key press when the handler produces a message.
    pub fn on_key_press(mut self, handler: impl Fn(&Key) -> Option<Message> + 'a) -> Self {
        self.key_handler = Some(Box::new(handler));
        self
    }

    pub fn align_right(mut self, align: bool) -> Self {
        self.align_right = align;
        self
    }

    /// Prefer the space above the anchor when the overlay fits there.
    pub fn prefer_above(mut self) -> Self {
        self.prefer_above = true;
        self
    }

    pub fn snap_within_viewport(mut self, snap: bool) -> Self {
        self.snap_within_viewport = snap;
        self
    }

    /// Position the overlay within the window even when its trigger is in a scrollable.
    pub fn within_window(mut self) -> Self {
        self.use_window_bounds = true;
        self
    }

    pub fn capture_outside_click(mut self, capture: bool) -> Self {
        self.capture_outside_click = capture;
        self
    }
}

#[derive(Default)]
struct ToggleState {
    open: bool,
}

impl<Message, ThemeT, RendererT> Widget<Message, ThemeT, RendererT>
    for BelowOverlay<'_, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
    Message: Clone,
{
    fn tag(&self) -> widget::tree::Tag {
        if self.toggle_on_click {
            widget::tree::Tag::of::<ToggleState>()
        } else {
            widget::tree::Tag::stateless()
        }
    }

    fn state(&self) -> widget::tree::State {
        if self.toggle_on_click {
            widget::tree::State::new(ToggleState::default())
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
        if self.toggle_on_click {
            let pressed = match event {
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                    cursor.position_over(*viewport)
                }
                Event::Touch(iced::touch::Event::FingerPressed { position, .. })
                    if viewport.contains(*position) =>
                {
                    Some(*position)
                }
                _ => None,
            };
            if pressed.is_some_and(|position| layout.bounds().contains(position)) {
                let state = tree.state.downcast_mut::<ToggleState>();
                state.open = !state.open;
                shell.invalidate_layout();
                shell.request_redraw();
                shell.capture_event();
                return;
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

        if self.show
            && self.capture_outside_click
            && matches!(event, Event::Mouse(_))
            && cursor.position().is_some_and(|position| !layout.bounds().contains(position))
        {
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
        if self.toggle_on_click && cursor.is_over(layout.bounds()) && cursor.is_over(*viewport) {
            return mouse::Interaction::Pointer;
        }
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
        let content_tree = children.next().unwrap();
        let toggle = self.toggle_on_click.then(|| tree.state.downcast_mut::<ToggleState>());
        let show = toggle.as_ref().map_or(self.show, |state| state.open);
        // The trigger's tooltip must give way to the popup, including externally opened menus.
        let content = if show {
            None
        } else {
            self.content.as_widget_mut().overlay(
                content_tree,
                layout,
                renderer,
                viewport,
                translation,
            )
        };

        let below = if show {
            let mut target_bounds = layout.bounds();
            target_bounds.x += translation.x;
            target_bounds.y += translation.y;
            Some(overlay::Element::new(Box::new(BelowOverlayElement {
                position: layout.position() + translation,
                target_bounds,
                viewport: *viewport,
                gap: self.gap,
                snap_within_viewport: self.snap_within_viewport,
                use_window_bounds: self.use_window_bounds,
                overlay: &mut self.overlay,
                tree: children.next().unwrap(),
                on_close: self.on_close.clone(),
                toggle,
                on_mouse_exit: self.on_mouse_exit.clone(),
                capture_outside_click: self.capture_outside_click,
                capture_keyboard: self.capture_keyboard,
                dismiss_on_escape: self.dismiss_on_escape,
                align_right: self.align_right,
                prefer_above: self.prefer_above,
                key_handler: self.key_handler.as_deref(),
            })))
        } else {
            None
        };

        if content.is_some() || below.is_some() {
            let group =
                overlay::Group::with_children(content.into_iter().chain(below).collect()).overlay();
            Some(if show { NestedOverlay::wrap(group) } else { group })
        } else {
            None
        }
    }
}

impl<'a, Message, ThemeT, RendererT> From<BelowOverlay<'a, Message, ThemeT, RendererT>>
    for Element<'a, Message, ThemeT, RendererT>
where
    Message: 'a + Clone,
    RendererT: iced::advanced::Renderer + 'a,
    ThemeT: 'a,
{
    fn from(widget: BelowOverlay<'a, Message, ThemeT, RendererT>) -> Self {
        Element::new(widget)
    }
}

struct BelowOverlayElement<'a, 'b, Message, ThemeT, RendererT> {
    position: Point,
    target_bounds: Rectangle,
    viewport: Rectangle,
    gap: f32,
    snap_within_viewport: bool,
    use_window_bounds: bool,
    overlay: &'b mut Element<'a, Message, ThemeT, RendererT>,
    tree: &'b mut widget::Tree,
    on_close: Option<Message>,
    toggle: Option<&'b mut ToggleState>,
    on_mouse_exit: Option<Message>,
    capture_outside_click: bool,
    capture_keyboard: bool,
    dismiss_on_escape: bool,
    align_right: bool,
    prefer_above: bool,
    key_handler: Option<&'b KeyHandler<'a, Message>>,
}

impl<Message: Clone, ThemeT, RendererT> BelowOverlayElement<'_, '_, Message, ThemeT, RendererT> {
    fn can_close(&self) -> bool {
        self.toggle.is_some() || self.on_close.is_some()
    }

    fn close(&mut self, shell: &mut Shell<'_, Message>) {
        if let Some(state) = self.toggle.as_deref_mut() {
            state.open = false;
            shell.invalidate_layout();
            shell.request_redraw();
        }
        if let Some(message) = &self.on_close {
            shell.publish(message.clone());
        }
    }
}

impl<Message, ThemeT, RendererT> overlay::Overlay<Message, ThemeT, RendererT>
    for BelowOverlayElement<'_, '_, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
    Message: Clone,
{
    fn overlay<'a>(
        &'a mut self,
        layout: Layout<'a>,
        renderer: &RendererT,
    ) -> Option<overlay::Element<'a, Message, ThemeT, RendererT>> {
        let content = layout.children().next()?;
        self.overlay.as_widget_mut().overlay(
            self.tree,
            content,
            renderer,
            &content.bounds(),
            Vector::ZERO,
        )
    }

    fn layout(&mut self, renderer: &RendererT, bounds: Size) -> layout::Node {
        let viewport = Rectangle::with_size(bounds);

        let placement_bounds = if self.use_window_bounds {
            viewport
        } else {
            self.viewport
        };

        let natural_max_h = if self.snap_within_viewport { viewport.height } else { bounds.height };
        let mut node = self.overlay.as_widget_mut().layout(
            self.tree,
            renderer,
            &layout::Limits::new(Size::ZERO, Size::new(viewport.width, natural_max_h)),
        );

        let place_above = (self.prefer_above
            && node.size().height
                <= available_space_above(self.target_bounds, placement_bounds, self.gap))
            || should_place_overlay_above(
                self.target_bounds,
                placement_bounds,
                node.size().height,
                self.gap,
            );

        if self.snap_within_viewport && (!self.use_window_bounds || self.prefer_above) {
            let available_height = if place_above {
                available_space_above(self.target_bounds, placement_bounds, self.gap)
            } else {
                available_space_below(self.target_bounds, placement_bounds, self.gap)
            }
            .max(0.0);

            if node.size().height > available_height {
                // 先确定展开方向，再按该方向的剩余空间收缩，避免覆盖触发控件。
                node = self.overlay.as_widget_mut().layout(
                    self.tree,
                    renderer,
                    &layout::Limits::new(Size::ZERO, Size::new(viewport.width, available_height)),
                );
            }
        }

        let x = if self.align_right {
            self.target_bounds.x + self.target_bounds.width - node.size().width
        } else {
            self.position.x
        };
        let overlay_position = compute_overlay_position(
            Rectangle {
                x,
                y: self.target_bounds.y,
                width: self.target_bounds.width,
                height: self.target_bounds.height,
            },
            placement_bounds,
            node.size(),
            self.gap,
            self.snap_within_viewport,
            place_above,
        );

        layout_with_backdrop(viewport, node.move_to(overlay_position))
    }

    fn operate(
        &mut self,
        layout: Layout<'_>,
        renderer: &RendererT,
        operation: &mut dyn widget::Operation,
    ) {
        if let Some(overlay_layout) = layout.children().next() {
            self.overlay.as_widget_mut().operate(self.tree, overlay_layout, renderer, operation);
        }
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
        if self.toggle.is_some()
            && matches!(
                event,
                Event::Window(iced::window::Event::Resized(_) | iced::window::Event::Unfocused)
            )
        {
            self.close(shell);
            return;
        }
        if self.dismiss_on_escape
            && let Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                ..
            }) = event
            && self.can_close()
        {
            self.close(shell);
            shell.capture_event();
            return;
        }
        if let Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. }) = event
            && let Some(message) = self.key_handler.and_then(|handler| handler(key))
        {
            shell.publish(message);
            shell.capture_event();
            return;
        }
        let Some(overlay_layout) = layout.children().next() else {
            return;
        };
        let overlay_bounds = overlay_layout.bounds();
        if let Some(close) = &self.on_mouse_exit {
            let exited = match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    !self.target_bounds.union(&overlay_bounds).contains(*position)
                }
                Event::Mouse(mouse::Event::CursorLeft) => true,
                Event::Mouse(mouse::Event::WheelScrolled { .. }) => !cursor.is_over(overlay_bounds),
                _ => false,
            };
            if exited {
                shell.publish(close.clone());
                return;
            }
        }
        let is_pointer = matches!(event, Event::Mouse(_) | Event::Touch(_));
        let cursor = match event {
            Event::Touch(
                iced::touch::Event::FingerPressed { position, .. }
                | iced::touch::Event::FingerMoved { position, .. }
                | iced::touch::Event::FingerLifted { position, .. }
                | iced::touch::Event::FingerLost { position, .. },
            ) => mouse::Cursor::Available(*position),
            _ => cursor,
        };
        let cursor_position = cursor.position();

        if matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                | Event::Touch(iced::touch::Event::FingerPressed { .. })
        )
            && self.can_close()
            && let Some(cursor_position) = cursor_position
            && !self.target_bounds.contains(cursor_position)
            && !overlay_bounds.contains(cursor_position)
        {
            self.close(shell);
            if self.capture_outside_click {
                shell.capture_event();
            }
            return;
        }

        let is_over_overlay = cursor_position.is_some_and(|p| overlay_bounds.contains(p));
        let is_over_target = cursor_position.is_some_and(|p| self.target_bounds.contains(p));
        let mouse_motion = matches!(
            event,
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft),
        );

        if !is_pointer
            || is_over_overlay
            || mouse_motion
            || matches!(
                event,
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                    | Event::Touch(
                        iced::touch::Event::FingerMoved { .. }
                            | iced::touch::Event::FingerLifted { .. }
                            | iced::touch::Event::FingerLost { .. }
                    )
            )
        {
            // Moving out of the popup clears hover and drag targets inside it.
            let cursor = if mouse_motion && !is_over_overlay {
                mouse::Cursor::Unavailable
            } else {
                cursor
            };
            let mut update_menu = |shell: &mut Shell<'_, Message>| {
                self.overlay.as_widget_mut().update(
                    self.tree,
                    event,
                    overlay_layout,
                    cursor,
                    renderer,
                    clipboard,
                    shell,
                    &overlay_bounds,
                );
            };
            if self.toggle.is_some() {
                let mut messages = Vec::new();
                let mut menu_shell = Shell::new(&mut messages);
                update_menu(&mut menu_shell);
                if !menu_shell.is_empty() {
                    self.close(shell);
                }
                shell.merge(menu_shell, std::convert::identity);
            } else {
                update_menu(shell);
            }
        }

        let keyboard_input = matches!(
            event,
            Event::Keyboard(iced::keyboard::Event::KeyPressed { .. })
                | Event::InputMethod(
                    iced::advanced::input_method::Event::Commit(_)
                        | iced::advanced::input_method::Event::Preedit(..)
                )
        );
        let capture_pointer = is_pointer
            && (is_over_overlay
                || (self.capture_outside_click
                    && (!is_over_target
                        || matches!(event, Event::Mouse(mouse::Event::WheelScrolled { .. })))));
        if capture_pointer || (self.capture_keyboard && keyboard_input) {
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &RendererT,
    ) -> mouse::Interaction {
        let Some(overlay_layout) = layout.children().next() else {
            return mouse::Interaction::None;
        };
        if !cursor.is_over(overlay_layout.bounds()) {
            return if self.capture_outside_click
                && cursor.is_over(layout.bounds())
                && !cursor.is_over(self.target_bounds)
            {
                mouse::Interaction::Idle
            } else {
                mouse::Interaction::None
            };
        }

        let viewport = if self.use_window_bounds {
            layout.bounds()
        } else {
            self.viewport
        };
        let interaction = self.overlay.as_widget().mouse_interaction(
            self.tree,
            overlay_layout,
            cursor,
            &viewport,
            renderer,
        );
        // Iced withholds the cursor from the base view only for non-None interactions.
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
        let Some(overlay_layout) = layout.children().next() else {
            return;
        };
        let bounds = overlay_layout.bounds();

        self.overlay.as_widget().draw(
            self.tree,
            renderer,
            theme,
            defaults,
            overlay_layout,
            cursor,
            &bounds,
        );
    }
}

#[cfg(test)]
#[path = "below_tests.rs"]
mod tests;

use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer, widget};
use iced::{Element, Length};
use iced::{Event, Point, Rectangle, Size, Theme, Vector};

type KeyPressHandler<'a, Message> =
    dyn Fn(&iced::keyboard::Key, iced::keyboard::Modifiers) -> Option<Message> + 'a;

fn compute_point_below_position(
    anchor: Point,
    target_bounds: Rectangle,
    viewport: Rectangle,
    overlay_size: Size,
    gap: f32,
    snap_within_viewport: bool,
    snap_within_target_bounds: bool,
) -> Point {
    let mut x = anchor.x;
    let mut y = anchor.y + gap;

    if snap_within_viewport || snap_within_target_bounds {
        let (min_x, min_y, max_x, max_y) = if snap_within_target_bounds {
            let min_x = target_bounds.x;
            let min_y = target_bounds.y;
            let max_x = (target_bounds.x + target_bounds.width - overlay_size.width).max(min_x);
            let max_y = (target_bounds.y + target_bounds.height - overlay_size.height).max(min_y);
            (min_x, min_y, max_x, max_y)
        } else {
            let min_x = viewport.x;
            let min_y = viewport.y;
            let max_x = (viewport.x + viewport.width - overlay_size.width).max(min_x);
            let max_y = (viewport.y + viewport.height - overlay_size.height).max(min_y);
            (min_x, min_y, max_x, max_y)
        };

        x = x.clamp(min_x, max_x);
        y = y.clamp(min_y, max_y);
    }

    Point::new(x, y)
}

pub struct PointBelowOverlay<'a, Message, ThemeT = Theme, RendererT = iced::Renderer> {
    content: Element<'a, Message, ThemeT, RendererT>,
    overlay: Element<'a, Message, ThemeT, RendererT>,
    show: bool,
    anchor: Point,
    gap: f32,
    snap_within_viewport: bool,
    snap_within_target_bounds: bool,
    use_window_bounds: bool,
    on_close: Option<Message>,
    capture_outside_click: bool,
    close_on_target_click: bool,
    dismiss_on_right_click: bool,
    anchor_is_global: bool,
    capture_keyboard: bool,
    on_key_press: Option<Box<KeyPressHandler<'a, Message>>>,
}

impl<'a, Message, ThemeT, RendererT> PointBelowOverlay<'a, Message, ThemeT, RendererT> {
    pub fn new(
        content: impl Into<Element<'a, Message, ThemeT, RendererT>>,
        overlay: impl Into<Element<'a, Message, ThemeT, RendererT>>,
    ) -> Self {
        Self {
            content: content.into(),
            overlay: overlay.into(),
            show: false,
            anchor: Point::ORIGIN,
            gap: 0.0,
            snap_within_viewport: true,
            snap_within_target_bounds: false,
            use_window_bounds: false,
            on_close: None,
            capture_outside_click: true,
            close_on_target_click: false,
            dismiss_on_right_click: false,
            anchor_is_global: false,
            capture_keyboard: false,
            on_key_press: None,
        }
    }

    pub fn show(mut self, show: bool) -> Self {
        self.show = show;
        self
    }

    pub fn anchor(mut self, anchor: Point) -> Self {
        self.anchor = anchor;
        self
    }

    pub fn global_anchor(mut self, anchor: Point) -> Self {
        self.anchor = anchor;
        self.anchor_is_global = true;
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

    pub fn capture_outside_click(mut self, capture: bool) -> Self {
        self.capture_outside_click = capture;
        self
    }

    pub fn close_on_target_click(mut self, close: bool) -> Self {
        self.close_on_target_click = close;
        self
    }

    /// An outside right press replaces this menu at the new target in one gesture.
    pub fn context_menu(mut self) -> Self {
        self.dismiss_on_right_click = true;
        self.close_on_target_click = true;
        self.capture_keyboard = true;
        self
    }

    pub fn capture_keyboard(mut self) -> Self {
        self.capture_keyboard = true;
        self
    }

    pub fn on_key_press(
        mut self,
        handler: impl Fn(&iced::keyboard::Key, iced::keyboard::Modifiers) -> Option<Message> + 'a,
    ) -> Self {
        self.on_key_press = Some(Box::new(handler));
        self
    }

    pub fn snap_within_viewport(mut self, snap: bool) -> Self {
        self.snap_within_viewport = snap;
        self
    }

    pub fn within_window(mut self) -> Self {
        self.use_window_bounds = true;
        self
    }

    pub fn snap_within_target_bounds(mut self, snap: bool) -> Self {
        self.snap_within_target_bounds = snap;
        self
    }
}

impl<Message, ThemeT, RendererT> Widget<Message, ThemeT, RendererT>
    for PointBelowOverlay<'_, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
    Message: Clone,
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

        let floating = if self.show {
            let base = layout.position() + translation;
            let anchor = if self.anchor_is_global {
                self.anchor
            } else {
                Point::new(base.x + self.anchor.x, base.y + self.anchor.y)
            };
            let mut target_bounds = layout.bounds();
            target_bounds.x += translation.x;
            target_bounds.y += translation.y;
            Some(overlay::Element::new(Box::new(PointBelowOverlayElement {
                anchor,
                target_bounds,
                viewport: *viewport,
                gap: self.gap,
                snap_within_viewport: self.snap_within_viewport,
                snap_within_target_bounds: self.snap_within_target_bounds,
                use_window_bounds: self.use_window_bounds,
                overlay: &mut self.overlay,
                tree: children.next().unwrap(),
                on_close: self.on_close.clone(),
                capture_outside_click: self.capture_outside_click,
                close_on_target_click: self.close_on_target_click,
                dismiss_on_right_click: self.dismiss_on_right_click,
                capture_keyboard: self.capture_keyboard,
                on_key_press: self.on_key_press.as_deref(),
            })))
        } else {
            None
        };

        if content.is_some() || floating.is_some() {
            Some(
                overlay::Group::with_children(content.into_iter().chain(floating).collect())
                    .overlay(),
            )
        } else {
            None
        }
    }
}

impl<'a, Message, ThemeT, RendererT> From<PointBelowOverlay<'a, Message, ThemeT, RendererT>>
    for Element<'a, Message, ThemeT, RendererT>
where
    Message: 'a + Clone,
    RendererT: iced::advanced::Renderer + 'a,
    ThemeT: 'a,
{
    fn from(widget: PointBelowOverlay<'a, Message, ThemeT, RendererT>) -> Self {
        Element::new(widget)
    }
}

struct PointBelowOverlayElement<'a, 'b, Message, ThemeT, RendererT> {
    anchor: Point,
    target_bounds: Rectangle,
    viewport: Rectangle,
    gap: f32,
    snap_within_viewport: bool,
    snap_within_target_bounds: bool,
    use_window_bounds: bool,
    overlay: &'b mut Element<'a, Message, ThemeT, RendererT>,
    tree: &'b mut widget::Tree,
    on_close: Option<Message>,
    capture_outside_click: bool,
    close_on_target_click: bool,
    dismiss_on_right_click: bool,
    capture_keyboard: bool,
    on_key_press: Option<&'b KeyPressHandler<'a, Message>>,
}

impl<Message, ThemeT, RendererT> overlay::Overlay<Message, ThemeT, RendererT>
    for PointBelowOverlayElement<'_, '_, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
    Message: Clone,
{
    fn layout(&mut self, renderer: &RendererT, bounds: Size) -> layout::Node {
        let viewport = Rectangle::with_size(bounds);

        let node = self.overlay.as_widget_mut().layout(
            self.tree,
            renderer,
            &layout::Limits::new(Size::ZERO, viewport.size()),
        );

        let size = node.size();

        let position = compute_point_below_position(
            self.anchor,
            self.target_bounds,
            if self.use_window_bounds { viewport } else { self.viewport },
            size,
            self.gap,
            self.snap_within_viewport,
            self.snap_within_target_bounds,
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

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &RendererT,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        if let Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) = event
            && let Some(handler) = self.on_key_press
            && let Some(message) = handler(key, *modifiers)
        {
            shell.publish(message);
            shell.capture_event();
            return;
        }

        let bounds = layout.bounds();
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

        if self.dismiss_on_right_click
            && matches!(event, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)))
            && cursor_position.is_some_and(|position| !bounds.contains(position))
            && let Some(on_close) = &self.on_close
        {
            shell.publish(on_close.clone());
            return;
        }

        if matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                | Event::Touch(iced::touch::Event::FingerPressed { .. }),
        )
            && let Some(on_close) = &self.on_close
            && let Some(cursor_position) = cursor_position
            && (self.close_on_target_click || !self.target_bounds.contains(cursor_position))
            && !bounds.contains(cursor_position)
        {
            shell.publish(on_close.clone());
            if self.capture_outside_click {
                shell.capture_event();
            }
        }

        self.overlay
            .as_widget_mut()
            .update(self.tree, event, layout, cursor, renderer, clipboard, shell, &bounds);

        if shell.is_event_captured() {
            return;
        }
        if self.capture_keyboard
            && matches!(
                event,
                Event::Keyboard(iced::keyboard::Event::KeyPressed { .. })
                    | Event::InputMethod(
                        iced::advanced::input_method::Event::Commit(_)
                            | iced::advanced::input_method::Event::Preedit(..)
                    )
            )
        {
            if matches!(
                event,
                Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                })
            ) && let Some(on_close) = &self.on_close
            {
                shell.publish(on_close.clone());
            }
            shell.capture_event();
            return;
        }

        if matches!(event, Event::Mouse(_) | Event::Touch(_))
            && let Some(cursor_position) = cursor_position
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
        if !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::None;
        }

        self.overlay
            .as_widget()
            .mouse_interaction(self.tree, layout, cursor, &layout.bounds(), renderer)
            .max(mouse::Interaction::Idle)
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
#[path = "point_below_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "point_below_controls_tests.rs"]
mod controls_tests;

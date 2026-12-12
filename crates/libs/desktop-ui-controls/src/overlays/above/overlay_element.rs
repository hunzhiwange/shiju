use iced::advanced::{Clipboard, Layout, Shell, layout, mouse, overlay, renderer, widget};
use iced::{Element, Event, Point, Rectangle, Size, Vector, alignment::Horizontal, keyboard, touch};

pub(super) fn compute_above_position(
    position: Point,
    target_bounds: Rectangle,
    viewport: Rectangle,
    overlay_size: Size,
    gap: f32,
    snap_within_viewport: bool,
) -> Point {
    let mut x = position.x;
    let mut y = target_bounds.y - gap - overlay_size.height;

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

pub(super) fn compute_point_above_position(
    anchor: Point,
    viewport: Rectangle,
    overlay_size: Size,
    gap: f32,
    snap_within_viewport: bool,
) -> Point {
    let mut x = anchor.x - overlay_size.width / 2.0;
    let mut y = anchor.y - gap - overlay_size.height;

    if snap_within_viewport {
        x = x.clamp(0.0, (viewport.width - overlay_size.width).max(0.0));
        y = y.clamp(0.0, (viewport.height - overlay_size.height).max(0.0));
    }

    Point::new(x, y)
}

pub(super) struct AboveOverlayElement<'a, 'b, Message, ThemeT, RendererT> {
    pub(super) position: Point,
    pub(super) target_bounds: Rectangle,
    pub(super) viewport: Rectangle,
    pub(super) gap: f32,
    pub(super) snap_within_viewport: bool,
    pub(super) overlay: &'b mut Element<'a, Message, ThemeT, RendererT>,
    pub(super) tree: &'b mut widget::Tree,
    pub(super) on_close: Option<Message>,
    pub(super) block_background_events: bool,
    pub(super) align_x: Horizontal,
    pub(super) flip_if_clipped: bool,
}

impl<Message, ThemeT, RendererT> overlay::Overlay<Message, ThemeT, RendererT>
    for AboveOverlayElement<'_, '_, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
    Message: Clone,
{
    fn layout(&mut self, renderer: &RendererT, bounds: Size) -> layout::Node {
        let viewport = Rectangle::with_size(bounds);

        let available_above = (self.target_bounds.y - self.viewport.y - self.gap).max(0.0);
        let below_y = self.target_bounds.y + self.target_bounds.height + self.gap;
        let available_below = (self.viewport.y + self.viewport.height - below_y).max(0.0);
        let can_flip =
            self.snap_within_viewport && self.flip_if_clipped && available_below > available_above;
        let max_height = if can_flip {
            available_below
        } else if self.snap_within_viewport {
            available_above
        } else {
            bounds.height
        };

        let node = self.overlay.as_widget_mut().layout(
            self.tree,
            renderer,
            &layout::Limits::new(Size::ZERO, Size::new(viewport.width, max_height)),
        );

        let size = node.size();

        let free_width = self.target_bounds.width - size.width;
        let offset = match self.align_x {
            Horizontal::Left => 0.0,
            Horizontal::Center => free_width / 2.0,
            Horizontal::Right => free_width,
        };
        let mut position = compute_above_position(
            Point::new(self.position.x + offset, self.position.y),
            self.target_bounds,
            self.viewport,
            size,
            self.gap,
            self.snap_within_viewport,
        );

        if can_flip && size.height > available_above {
            position.y = below_y;
        }
        node.move_to(position)
    }

    fn operate(
        &mut self,
        layout: Layout<'_>,
        renderer: &RendererT,
        operation: &mut dyn widget::Operation,
    ) {
        self.overlay.as_widget_mut().operate(self.tree, layout, renderer, operation);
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
            &self.viewport,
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
        let bounds = layout.bounds();

        if self.block_background_events
            && matches!(
                event,
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                })
            )
            && let Some(on_close) = &self.on_close
        {
            shell.publish(on_close.clone());
            shell.capture_event();
            return;
        }

        let dismiss_point = match event {
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if self.block_background_events => cursor.position(),
            Event::Touch(touch::Event::FingerLifted { position, .. })
                if self.block_background_events => Some(*position),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if !self.block_background_events => cursor.position(),
            _ => None,
        };
        if let Some(on_close) = &self.on_close
            && let Some(point) = dismiss_point
            && !bounds.contains(point)
        {
            shell.publish(on_close.clone());
            shell.capture_event();
        }

        self.overlay
            .as_widget_mut()
            .update(self.tree, event, layout, cursor, renderer, clipboard, shell, &bounds);

        let user_input_event =
            matches!(event, Event::Mouse(_) | Event::Touch(_) | Event::Keyboard(_));
        if self.block_background_events && user_input_event {
            shell.capture_event();
        } else if matches!(event, Event::Mouse(_))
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
        let interaction = self.overlay.as_widget().mouse_interaction(
            self.tree,
            layout,
            cursor,
            &self.viewport,
            renderer,
        );

        if interaction == mouse::Interaction::None
            && cursor.is_over(if self.block_background_events {
                self.viewport
            } else {
                layout.bounds()
            })
        {
            mouse::Interaction::Idle
        } else {
            interaction
        }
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

#[allow(dead_code)]
pub(super) struct PointAboveOverlayElement<'a, 'b, Message, ThemeT, RendererT> {
    pub(super) anchor: Point,
    pub(super) target_bounds: Rectangle,
    pub(super) viewport: Rectangle,
    pub(super) gap: f32,
    pub(super) snap_within_viewport: bool,
    pub(super) overlay: &'b mut Element<'a, Message, ThemeT, RendererT>,
    pub(super) tree: &'b mut widget::Tree,
    pub(super) on_close: Option<Message>,
}

impl<Message, ThemeT, RendererT> overlay::Overlay<Message, ThemeT, RendererT>
    for PointAboveOverlayElement<'_, '_, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
    Message: Clone,
{
    fn layout(&mut self, renderer: &RendererT, bounds: Size) -> layout::Node {
        let viewport = Rectangle::with_size(bounds);

        let space_above = self.anchor.y - self.gap;
        let max_h = if self.snap_within_viewport { space_above.max(0.0) } else { bounds.height };

        let node = self.overlay.as_widget_mut().layout(
            self.tree,
            renderer,
            &layout::Limits::new(Size::ZERO, Size::new(viewport.width, max_h)),
        );

        let size = node.size();

        let position = compute_point_above_position(
            self.anchor,
            self.viewport,
            size,
            self.gap,
            self.snap_within_viewport,
        );

        node.move_to(position)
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
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && let Some(on_close) = &self.on_close
            && let Some(cursor_position) = cursor.position()
        {
            let bounds = layout.bounds();
            if !bounds.contains(cursor_position) {
                shell.publish(on_close.clone());
                shell.capture_event();
            }
        }

        let bounds = layout.bounds();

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
        self.overlay.as_widget().mouse_interaction(
            self.tree,
            layout,
            cursor,
            &self.viewport,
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
        let bounds = layout.bounds();

        self.overlay
            .as_widget()
            .draw(self.tree, renderer, theme, defaults, layout, cursor, &bounds);
    }
}

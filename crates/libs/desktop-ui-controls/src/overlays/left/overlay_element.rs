use super::*;

pub(super) struct LeftOverlayElement<'a, 'b, Message, ThemeT, RendererT> {
    pub(super) position: Point,
    pub(super) target_bounds: Rectangle,
    pub(super) viewport: Rectangle,
    pub(super) gap: f32,
    // snap 开关让浮层在靠近窗口边缘时仍保持可见。
    pub(super) snap_within_viewport: bool,
    pub(super) overlay: &'b mut Element<'a, Message, ThemeT, RendererT>,
    pub(super) tree: &'b mut widget::Tree,
    pub(super) on_close: Option<Message>,
}

impl<Message, ThemeT, RendererT> overlay::Overlay<Message, ThemeT, RendererT>
    for LeftOverlayElement<'_, '_, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
    Message: Clone,
{
    fn layout(&mut self, renderer: &RendererT, bounds: Size) -> layout::Node {
        let viewport = Rectangle::with_size(bounds);

        // snap 开关让浮层在靠近窗口边缘时仍保持可见。
        let max_w = if self.snap_within_viewport { viewport.width } else { bounds.width };
        let node = self.overlay.as_widget_mut().layout(
            self.tree,
            renderer,
            &layout::Limits::new(Size::ZERO, Size::new(max_w, viewport.height)),
        );

        let size = node.size();

        let position = compute_left_position(
            self.position,
            self.target_bounds,
            self.viewport,
            size,
            self.gap,
            self.snap_within_viewport,
        );

        node.move_to(position)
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

        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && let Some(on_close) = &self.on_close
            && let Some(cursor_position) = cursor.position()
            && !self.target_bounds.contains(cursor_position)
            && !bounds.contains(cursor_position)
        {
            shell.publish(on_close.clone());
            shell.capture_event();
        }

        self.overlay
            .as_widget_mut()
            .update(self.tree, event, layout, cursor, renderer, clipboard, shell, &bounds);

        if matches!(event, Event::Mouse(_)) {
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

pub(super) struct PointLeftOverlayElement<'a, 'b, Message, ThemeT, RendererT> {
    pub(super) anchor: Point,
    pub(super) viewport: Rectangle,
    pub(super) gap: f32,
    // snap 开关让浮层在靠近窗口边缘时仍保持可见。
    pub(super) snap_within_viewport: bool,
    pub(super) overlay: &'b mut Element<'a, Message, ThemeT, RendererT>,
    pub(super) tree: &'b mut widget::Tree,
    pub(super) on_close: Option<Message>,
    // capture_events 控制被动浮层是否阻止事件继续传递到底层内容。
    pub(super) capture_events: bool,
}

impl<Message, ThemeT, RendererT> overlay::Overlay<Message, ThemeT, RendererT>
    for PointLeftOverlayElement<'_, '_, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
    Message: Clone,
{
    fn layout(&mut self, renderer: &RendererT, bounds: Size) -> layout::Node {
        let viewport = Rectangle::with_size(bounds);

        // snap 开关让浮层在靠近窗口边缘时仍保持可见。
        let max_w = if self.snap_within_viewport { viewport.width } else { bounds.width };
        let node = self.overlay.as_widget_mut().layout(
            self.tree,
            renderer,
            &layout::Limits::new(Size::ZERO, Size::new(max_w, viewport.height)),
        );

        let size = node.size();

        let position = compute_point_left_position(
            self.anchor,
            self.viewport,
            size,
            self.gap,
            self.snap_within_viewport,
        );

        node.move_to(position)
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
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && let Some(on_close) = &self.on_close
            && let Some(cursor_position) = cursor.position()
        {
            if !bounds.contains(cursor_position) {
                #[cfg(debug_assertions)]
                println!(
                    "PointLeftOverlay: Closing overlay (click outside). Bounds: {:?}, Cursor: {:?}",
                    bounds, cursor_position
                );
                shell.publish(on_close.clone());
                shell.capture_event();
            } else {
                #[cfg(debug_assertions)]
                println!(
                    "PointLeftOverlay: Click inside. Bounds: {:?}, Cursor: {:?}",
                    bounds, cursor_position
                );
            }
        }

        self.overlay
            .as_widget_mut()
            .update(self.tree, event, layout, cursor, renderer, clipboard, shell, &bounds);

        if self.capture_events && matches!(event, Event::Mouse(_)) {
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

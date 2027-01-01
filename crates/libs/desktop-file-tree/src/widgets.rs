use iced::advanced::{Clipboard, Layout, Shell, Widget, mouse, widget};
use iced::{Element, Event, Length, Point, Rectangle, Theme, Vector};

pub struct RightClickArea<'a, Message, ThemeT = Theme, RendererT = iced::Renderer> {
    content: Element<'a, Message, ThemeT, RendererT>,
    on_right_click: Box<dyn Fn(Point) -> Message + 'a>,
    on_left_press: Option<Message>,
    on_left_release: Option<Message>,
    drop_messages: Option<(Message, Message)>,
    surface_messages: Option<(Message, Message)>,
    tracks_window_cursor: bool,
    row_identity: Option<(&'static str, String)>,
    on_external_drop: Option<Box<dyn Fn(std::path::PathBuf) -> Message + 'a>>,
    on_cancel: Option<Message>,
    on_select: Option<Box<dyn Fn(iced::keyboard::Modifiers) -> Message + 'a>>,
}

#[derive(Default)]
struct RightClickAreaState {
    row_identity: Option<(&'static str, String)>,
    press_pos: Option<Point>,
    event_position: Option<Point>,
    dragging_started: bool,
    drop_consumed: bool,
    modifiers: iced::keyboard::Modifiers,
    press_modifiers: iced::keyboard::Modifiers,
}

impl<'a, Message, ThemeT, RendererT> RightClickArea<'a, Message, ThemeT, RendererT> {
    pub fn new(
        content: Element<'a, Message, ThemeT, RendererT>,
        on_right_click: Box<dyn Fn(Point) -> Message + 'a>,
        on_left_press: Option<Message>,
        on_left_release: Option<Message>,
    ) -> Self {
        Self {
            content,
            on_right_click,
            on_left_press,
            on_left_release,
            drop_messages: None,
            surface_messages: None,
            tracks_window_cursor: false,
            row_identity: None,
            on_external_drop: None,
            on_cancel: None,
            on_select: None,
        }
    }
    pub fn file_tree_drop(mut self, hover: Message, request: Message) -> Self {
        self.drop_messages = Some((hover, request));
        self
    }

    pub fn external_file_drop(
        mut self,
        callback: impl Fn(std::path::PathBuf) -> Message + 'a,
    ) -> Self {
        self.on_external_drop = Some(Box::new(callback));
        self
    }

    pub fn file_tree_surface(mut self, clear: Message, cancel: Message) -> Self {
        self.surface_messages = Some((clear, cancel));
        self
    }

    pub fn track_window_cursor(mut self) -> Self {
        self.tracks_window_cursor = true;
        self
    }

    pub fn for_row(mut self, kind: &'static str, path: String) -> Self {
        self.row_identity = Some((kind, path));
        self
    }

    pub fn on_select(
        mut self,
        callback: impl Fn(iced::keyboard::Modifiers) -> Message + 'a,
    ) -> Self {
        self.on_select = Some(Box::new(callback));
        self
    }

    pub fn on_drag_cancel(mut self, message: Message) -> Self {
        self.on_cancel = Some(message);
        self
    }
}

impl<'a, Message, ThemeT, RendererT> Widget<Message, ThemeT, RendererT>
    for RightClickArea<'a, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
    Message: Clone,
{
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<RightClickAreaState>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(RightClickAreaState {
            row_identity: self.row_identity.clone(),
            ..RightClickAreaState::default()
        })
    }

    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        if tree.state.downcast_ref::<RightClickAreaState>().row_identity != self.row_identity {
            *tree = widget::Tree::new(self as &dyn Widget<Message, ThemeT, RendererT>);
            return;
        }
        tree.diff_children(&[&self.content]);
    }

    fn size(&self) -> iced::Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &RendererT,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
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
        style: &iced::advanced::renderer::Style,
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
        let cancelled = matches!(event, Event::Window(iced::window::Event::Unfocused))
            || matches!(
                event,
                Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                })
            );
        if let Some((clear, cancel)) = &self.surface_messages {
            if matches!(
                event,
                Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::WheelScrolled { .. })
            ) {
                shell.publish(clear.clone());
            }
            if cancelled {
                shell.publish(cancel.clone());
            }
        }
        let state = tree.state.downcast_mut::<RightClickAreaState>();
        match event {
            Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers))
            | Event::Keyboard(iced::keyboard::Event::KeyPressed { modifiers, .. })
            | Event::Keyboard(iced::keyboard::Event::KeyReleased { modifiers, .. }) => {
                state.modifiers = *modifiers;
            }
            Event::Window(iced::window::Event::Unfocused) => {
                state.modifiers = iced::keyboard::Modifiers::default();
            }
            _ => {}
        }
        if cancelled {
            if state.dragging_started
                && let Some(message) = &self.on_cancel
            {
                shell.publish(message.clone());
            }
            if !self.tracks_window_cursor {
                tree.children[0] = widget::Tree::new(&self.content);
            }
            state.press_pos = None;
            state.dragging_started = false;
            state.event_position = None;
            state.drop_consumed = false;
        }
        if self.drop_messages.is_none()
            || matches!(event, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)))
        {
            state.drop_consumed = false;
        }
        let cursor = if self.tracks_window_cursor {
            match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    state.event_position = Some(*position);
                    match cursor {
                        mouse::Cursor::Available(_) => mouse::Cursor::Available(*position),
                        mouse::Cursor::Levitating(_) => mouse::Cursor::Levitating(*position),
                        mouse::Cursor::Unavailable => cursor,
                    }
                }
                Event::Mouse(mouse::Event::CursorLeft) => {
                    state.event_position = None;
                    mouse::Cursor::Unavailable
                }
                Event::Mouse(mouse::Event::CursorEntered)
                | Event::Window(iced::window::Event::Focused) => {
                    state.event_position = None;
                    cursor
                }
                Event::Window(iced::window::Event::RedrawRequested(_)) => {
                    state.event_position = cursor.position();
                    cursor
                }
                Event::Mouse(
                    mouse::Event::ButtonPressed(_)
                    | mouse::Event::ButtonReleased(_)
                    | mouse::Event::WheelScrolled { .. },
                ) if cursor.position().is_some() => {
                    state.event_position.map(mouse::Cursor::Available).unwrap_or(cursor)
                }
                _ => cursor,
            }
        } else {
            cursor
        };
        #[cfg(target_os = "macos")]
        let cursor = if self.surface_messages.is_some()
            && matches!(event, Event::Window(iced::window::Event::FileDropped(_)))
        {
            super::native_drop::cursor_position()
                .map(mouse::Cursor::Available)
                .unwrap_or(mouse::Cursor::Unavailable)
        } else {
            cursor
        };
        let visible = layout.bounds().intersection(viewport);
        let hit = cursor
            .position()
            .is_some_and(|point| visible.is_some_and(|bounds| bounds.contains(point)));

        let viewport_origin = if viewport.x.is_finite() && viewport.y.is_finite() {
            Vector::new(viewport.x, viewport.y)
        } else {
            Vector::ZERO
        };
        if let Event::Mouse(mouse::Event::ButtonPressed(button)) = event
            && matches!(button, mouse::Button::Left)
            && (self.on_left_press.is_some() || self.on_select.is_some())
            && !shell.is_event_captured()
            && let Some(pos) = cursor.position()
            && hit
        {
            state.press_pos = Some(pos - viewport_origin);
            state.press_modifiers = state.modifiers;
            state.dragging_started = false;
        }

        if matches!(event, Event::Mouse(mouse::Event::CursorMoved { .. }))
            && !state.dragging_started
            && let Some(anchor) = state.press_pos
            && let Some(position) = cursor.land().position()
            && let Some(msg) = &self.on_left_press
        {
            let position = position - viewport_origin;
            let dx = position.x - anchor.x;
            let dy = position.y - anchor.y;
            if (dx * dx + dy * dy) >= 9.0 {
                state.dragging_started = true;
                shell.publish(msg.clone());
            }
        }

        let mut suppress_release = false;
        if let Event::Mouse(mouse::Event::ButtonReleased(button)) = event
            && matches!(button, mouse::Button::Left)
        {
            let pressed = state.press_pos.take().is_some();
            suppress_release =
                pressed && (state.dragging_started || !hit || shell.is_event_captured());
            if pressed
                && !suppress_release
                && let Some(select) = &self.on_select
            {
                shell.publish(select(state.press_modifiers));
                shell.capture_event();
                suppress_release = true;
            }
            if state.dragging_started
                && let Some(msg) = &self.on_left_release
            {
                shell.publish(msg.clone());
            }
            state.dragging_started = false;
        }

        if suppress_release {
            tree.children[0] = widget::Tree::new(&self.content);
        } else {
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
        if let Event::Mouse(mouse::Event::ButtonPressed(button)) = event
            && matches!(button, mouse::Button::Right)
            && !shell.is_event_captured()
            && !self.tracks_window_cursor
            && let Some(pos) = cursor.position()
            && hit
        {
            let bounds = layout.bounds();
            let local = Point::new(pos.x - bounds.x, pos.y - bounds.y);
            shell.publish((self.on_right_click)(local));
            shell.capture_event();
        }

        if hit
            && !shell.is_event_captured()
            && let Event::Window(iced::window::Event::FileDropped(path)) = event
            && let Some(callback) = &self.on_external_drop
        {
            shell.publish(callback(path.clone()));
            shell.capture_event();
        }
        if !cancelled
            && hit
            && !state.drop_consumed
            && !shell.is_event_captured()
            && let Some((hover, request)) = &self.drop_messages
        {
            match event {
                Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                    shell.publish(hover.clone());
                    shell.capture_event();
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    state.drop_consumed = true;
                    shell.publish(request.clone());
                    shell.capture_event();
                }
                _ => {}
            }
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

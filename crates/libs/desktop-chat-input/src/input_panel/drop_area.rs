use iced::advanced::{Clipboard, Layout, Shell, Widget, mouse, widget};
use iced::{Event, Rectangle};

pub struct DropArea<'a, MessageT, ThemeT = iced::Theme, RendererT = iced::Renderer> {
    content: iced::Element<'a, MessageT, ThemeT, RendererT>,
    on_drop: Option<MessageT>,
    on_hover_changed: Option<(MessageT, MessageT)>,
    track_hover: bool,
    on_native_drop: Option<Box<dyn Fn(std::path::PathBuf) -> MessageT + 'a>>,
    native_cursor: Option<fn() -> Option<iced::Point>>,
    capture_release: bool,
}

impl<'a, MessageT, ThemeT, RendererT> DropArea<'a, MessageT, ThemeT, RendererT> {
    pub fn new(
        content: iced::Element<'a, MessageT, ThemeT, RendererT>,
        on_drop: impl Into<Option<MessageT>>,
        on_hover_changed: Option<(MessageT, MessageT)>,
        track_hover: bool,
    ) -> Self {
        Self {
            content,
            on_drop: on_drop.into(),
            on_hover_changed,
            track_hover,
            on_native_drop: None,
            native_cursor: None,
            capture_release: false,
        }
    }
}

impl<'a, MessageT, ThemeT, RendererT> DropArea<'a, MessageT, ThemeT, RendererT> {
    pub fn on_native_drop(
        mut self,
        callback: impl Fn(std::path::PathBuf) -> MessageT + 'a,
    ) -> Self {
        self.on_native_drop = Some(Box::new(callback));
        self
    }

    pub fn with_native_cursor(mut self, position: fn() -> Option<iced::Point>) -> Self {
        self.native_cursor = Some(position);
        self
    }

    pub fn capture_release(mut self) -> Self {
        self.capture_release = true;
        self
    }
}

impl<'a, MessageT, ThemeT, RendererT> Widget<MessageT, ThemeT, RendererT>
    for DropArea<'a, MessageT, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
    MessageT: Clone,
{
    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(&[&self.content]);
    }

    fn size(&self) -> iced::Size<iced::Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> iced::Size<iced::Length> {
        self.content.as_widget().size_hint()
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
        shell: &mut Shell<'_, MessageT>,
        viewport: &Rectangle,
    ) {
        let drop_cursor = match event {
            Event::Window(iced::window::Event::FileDropped(_)) if !cursor.is_levitating() => {
                self.native_cursor
                    .and_then(|position| position())
                    .map_or(cursor, mouse::Cursor::Available)
            }
            _ => cursor,
        };
        let hovered = layout
            .bounds()
            .intersection(viewport)
            .is_some_and(|bounds| drop_cursor.is_over(bounds));
        if (self.track_hover || (self.on_native_drop.is_some() && matches!(event, Event::Window(iced::window::Event::FileDropped(_)))))
            && let Some((on_hovered, on_not_hovered)) = &self.on_hover_changed
            && matches!(
                event,
                Event::Mouse(mouse::Event::CursorMoved { .. })
                    | Event::Mouse(mouse::Event::ButtonPressed(_))
                    | Event::Mouse(mouse::Event::ButtonReleased(_))
                    | Event::Window(iced::window::Event::FileHovered(_))
                    | Event::Window(iced::window::Event::FilesHoveredLeft)
                    | Event::Window(iced::window::Event::FileDropped(_))
            )
        {
            shell.publish(if hovered { on_hovered.clone() } else { on_not_hovered.clone() });
        }

        if matches!(
            event,
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                | Event::Window(iced::window::Event::FileDropped(_))
        )
            && hovered
            && !shell.is_event_captured()
        {
            if let Event::Window(iced::window::Event::FileDropped(path)) = event
                && let Some(callback) = &self.on_native_drop
            {
                shell.publish(callback(path.clone()));
                shell.capture_event();
            } else if let Some(on_drop) = &self.on_drop {
                shell.publish(on_drop.clone());
                if self.capture_release {
                    shell.capture_event();
                    return;
                }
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
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, MessageT, ThemeT, RendererT>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

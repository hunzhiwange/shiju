use std::path::PathBuf;

use crate::app::Message;
use desktop_task_board::detail::{AttachmentPasteTarget, Event as DetailEvent};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer, widget};
use iced::{Border, Color, Element, Event, Length, Rectangle, Size, Theme, Vector};

#[derive(Default)]
struct DropZoneState {
    pointer_inside: bool,
    dragging: bool,
    hovered: bool,
}

fn theme_highlight(theme: &Theme) -> (Color, Color) {
    let primary = theme.extended_palette().primary.base;
    (primary.color, primary.text)
}

#[cfg(all(target_os = "macos", not(test)))]
fn drag_cursor(event: &Event) -> Option<iced::Point> {
    use std::cell::Cell;
    use std::time::Instant;

    // All comment targets share one AppKit window lookup per frame.
    let Event::Window(iced::window::Event::RedrawRequested(now)) = event else {
        return desktop_file_tree::native_drop::cursor_position();
    };
    thread_local! {
        static FRAME: Cell<Option<(Instant, Option<iced::Point>)>> = const { Cell::new(None) };
    }
    FRAME.with(|frame| {
        if let Some((time, position)) = frame.get()
            && time == *now
        {
            return position;
        }
        let position = desktop_file_tree::native_drop::cursor_position();
        frame.set(Some((*now, position)));
        position
    })
}

fn contains_hovered_zone(tree: &widget::Tree) -> bool {
    (tree.tag == widget::tree::Tag::of::<DropZoneState>()
        && tree.state.downcast_ref::<DropZoneState>().hovered)
        || tree.children.iter().any(contains_hovered_zone)
}

pub(in crate::app::views::task_board) struct AttachmentDropZone<
    'a,
    MessageT = Message,
    ThemeT = Theme,
    RendererT = iced::Renderer,
> {
    content: Element<'a, MessageT, ThemeT, RendererT>,
    radius: f32,
    paste_target: Option<AttachmentPasteTarget>,
    on_drop: Box<dyn Fn(PathBuf) -> MessageT + 'a>,
    highlight: fn(&ThemeT) -> (Color, Color),
}

impl<'a, MessageT, ThemeT, RendererT> AttachmentDropZone<'a, MessageT, ThemeT, RendererT> {
    pub(in crate::app::views::task_board) fn new(
        content: Element<'a, MessageT, ThemeT, RendererT>,
        radius: f32,
        on_drop: impl Fn(PathBuf) -> MessageT + 'a,
        highlight: fn(&ThemeT) -> (Color, Color),
    ) -> Self {
        Self { content, radius, paste_target: None, on_drop: Box::new(on_drop), highlight }
    }
}

pub(super) fn detail_zone<'a>(
    content: impl Into<Element<'a, Message>>,
    radius: f32,
    target: Option<AttachmentPasteTarget>,
) -> Element<'a, Message> {
    let content = content.into();
    let Some(target) = target.filter(|_| !cfg!(target_arch = "wasm32")) else {
        return content;
    };
    let drop_target = target.clone();
    let mut zone = AttachmentDropZone::new(
        content,
        radius,
        move |path| {
            super::detail::event(DetailEvent::DropAttachment { target: drop_target.clone(), path })
        },
        theme_highlight,
    );
    zone.paste_target = Some(target);
    Element::new(zone)
}

#[derive(Default)]
struct FindPasteTarget {
    editors: Vec<(widget::Id, AttachmentPasteTarget)>,
    focused: bool,
    editor: Option<AttachmentPasteTarget>,
    hovered: Option<AttachmentPasteTarget>,
    default_to_body: bool,
}

impl widget::Operation<DetailEvent> for FindPasteTarget {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn widget::Operation<DetailEvent>)) {
        operate(self);
    }

    fn focusable(
        &mut self,
        id: Option<&widget::Id>,
        _: Rectangle,
        state: &mut dyn widget::operation::Focusable,
    ) {
        if state.is_focused() {
            self.focused = true;
            self.editor = self
                .editors
                .iter()
                .find(|(key, _)| Some(key) == id)
                .map(|(_, target)| target.clone());
        }
    }

    fn custom(&mut self, _: Option<&widget::Id>, _: Rectangle, state: &mut dyn std::any::Any) {
        // Parents report first, so a nested composer wins over its thread.
        if let Some(target) = state.downcast_ref::<AttachmentPasteTarget>() {
            self.hovered = Some(target.clone());
        }
    }

    fn finish(&self) -> widget::operation::Outcome<DetailEvent> {
        use widget::operation::Outcome;
        if self.focused && self.editor.is_none() {
            return Outcome::None;
        }
        if let Some(target) = &self.hovered {
            return Outcome::Some(DetailEvent::PasteAtPointer {
                target: target.clone(),
                editor: self.editor.clone(),
            });
        }
        if let Some(editor) = &self.editor {
            return Outcome::Some(DetailEvent::PasteIntoTarget(editor.clone()));
        }
        if self.default_to_body {
            return Outcome::Some(DetailEvent::PasteAtPointer {
                target: AttachmentPasteTarget::TaskBody,
                editor: None,
            });
        }
        Outcome::None
    }
}

pub(in crate::app) fn paste_detail(app: &crate::app::App) -> iced::Task<Message> {
    use desktop_task_board::detail::FORM_PROMPT_EDITOR_ID;
    let board = &app.task_board;
    let editing = board.task_board_editing_task_id.as_ref() == Some(&board.detail.task_id);
    let mut editors: Vec<_> = board
        .detail
        .comment_drafts
        .keys()
        .map(|target| (target.editor_id(), AttachmentPasteTarget::Comment(target.clone())))
        .collect();
    if editing {
        editors.push((widget::Id::new(FORM_PROMPT_EDITOR_ID), AttachmentPasteTarget::FormPrompt));
    }
    widget::operate(FindPasteTarget {
        editors,
        default_to_body: (app.navigation_tabs.screen == crate::app::Screen::TaskBoard
            || crate::app::resource_tabs::active_promoted(app).is_some())
            && !board.work_detail_inline
            && !editing
            && board.detail.comment_edit.is_none(),
        ..Default::default()
    })
    .map(super::detail::event)
}

pub(in crate::app) fn wrap<'a>(
    content: impl Into<Element<'a, Message>>,
    radius: f32,
    on_drop: Option<impl Fn(PathBuf) -> Message + 'a>,
) -> Element<'a, Message> {
    let content = content.into();
    if cfg!(target_arch = "wasm32") {
        return content;
    }
    match on_drop {
        Some(callback) => {
            Element::new(AttachmentDropZone::new(content, radius, callback, theme_highlight))
        }
        None => content,
    }
}

impl<'a, MessageT, ThemeT, RendererT> Widget<MessageT, ThemeT, RendererT>
    for AttachmentDropZone<'a, MessageT, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
{
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<DropZoneState>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(DropZoneState::default())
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
        if tree.state.downcast_ref::<DropZoneState>().pointer_inside
            && let Some(target) = &mut self.paste_target
        {
            operation.custom(None, layout.bounds(), target);
        }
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
        let state = tree.state.downcast_ref::<DropZoneState>();
        if state.hovered
            && let Some(visible) = layout.bounds().intersection(viewport)
        {
            let (accent, foreground) = (self.highlight)(theme);
            renderer.fill_quad(
                renderer::Quad {
                    bounds: visible,
                    border: Border { color: accent, width: 2.0, radius: self.radius.into() },
                    ..renderer::Quad::default()
                },
                accent.scale_alpha(0.14),
            );
            if visible.width >= 36.0 && visible.height >= 36.0 {
                let center = visible.center();
                for (width, height, color) in
                    [(28.0, 28.0, accent), (14.0, 2.0, foreground), (2.0, 14.0, foreground)]
                {
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: Rectangle {
                                x: center.x - width / 2.0,
                                y: center.y - height / 2.0,
                                width,
                                height,
                            },
                            border: Border::default().rounded(width.min(height) / 2.0),
                            ..renderer::Quad::default()
                        },
                        color,
                    );
                }
            }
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

        let state = tree.state.downcast_mut::<DropZoneState>();
        state.pointer_inside = !matches!(event, Event::Mouse(mouse::Event::CursorLeft))
            && layout.bounds().intersection(viewport).is_some_and(|bounds| cursor.is_over(bounds));
        let was_hovered = state.hovered;
        match event {
            Event::Window(iced::window::Event::FileHovered(_)) => {
                state.dragging = true;
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.dragging => {}
            // AppKit reports entry once, then ordinary mouse motion can pause until drop.
            #[cfg(target_os = "macos")]
            Event::Window(iced::window::Event::RedrawRequested(now)) if state.dragging => {
                shell.request_redraw_at(*now + std::time::Duration::from_millis(33));
            }
            Event::Window(iced::window::Event::FileDropped(_)) => state.dragging = false,
            Event::Window(iced::window::Event::FilesHoveredLeft)
            | Event::Mouse(mouse::Event::CursorLeft) => {
                state.dragging = false;
                state.hovered = false;
                if was_hovered {
                    shell.request_redraw();
                }
                return;
            }
            _ => return,
        }

        #[cfg(all(target_os = "macos", not(test)))]
        let cursor = drag_cursor(event).map(mouse::Cursor::Available).unwrap_or(cursor);
        let hit = !shell.is_event_captured()
            && layout.bounds().intersection(viewport).is_some_and(|bounds| cursor.is_over(bounds));
        if let Event::Window(iced::window::Event::FileDropped(path)) = event {
            state.hovered = false;
            if hit {
                shell.publish((self.on_drop)(path.clone()));
                shell.capture_event();
            }
        } else {
            // Let the innermost target win without capturing motion or redraw events.
            state.hovered = hit && !contains_hovered_zone(&tree.children[0]);
            if state.hovered && matches!(event, Event::Window(iced::window::Event::FileHovered(_)))
            {
                shell.capture_event();
            }
        }
        if was_hovered != state.hovered {
            shell.request_redraw();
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
        translation: Vector,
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

#[cfg(test)]
#[path = "drop_zone_tests.rs"]
mod tests;

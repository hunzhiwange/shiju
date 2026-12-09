use super::Editor;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, input_method, layout, overlay, renderer};
use iced::{
    Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, mouse, touch, window,
};
use iced_code_editor::Message;

pub(super) fn view(editor: &Editor) -> Element<'_, Message> {
    let content = editor.inner.view();
    if editor.inner.is_focused() || editor.composing {
        Element::new(ObserveInput { content, editor })
    } else {
        content
    }
}

struct ObserveInput<'a> {
    content: Element<'a, Message>,
    editor: &'a Editor,
}

impl Widget<Message, Theme, Renderer> for ObserveInput<'_> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if self.editor.composing {
            match event {
                Event::Window(window::Event::Unfocused) => shell.publish(Message::ImeClosed),
                Event::InputMethod(input_method::Event::Opened | input_method::Event::Closed) => {
                    shell.publish(Message::ImeClosed);
                    return;
                }
                Event::InputMethod(input_method::Event::Preedit(text, _)) if text.is_empty() => {
                    shell.publish(Message::ImeClosed);
                    return;
                }
                _ => {}
            }

            #[cfg(target_os = "macos")]
            if !shell.is_event_captured()
                && self.editor.inner.is_focused()
                && !self.editor.inner.is_dialog_open()
                && matches!(
                    self.editor.inner.vim_mode(),
                    None | Some(iced_code_editor::VimMode::Insert)
                )
                && let Some(character) = direct_input(event)
            {
                // Winit's macOS IME path sends composing text as IME events. A plain
                // printable key here means the canvas's remaining preedit is stale.
                shell.publish(Message::ImeClosed);
                shell.publish(Message::CharacterInput(character));
                shell.capture_event();
                return;
            }
        }

        // The editor leaves external focus changes to the host.
        if self.editor.inner.is_focused()
            && pressed_outside(event, cursor, layout.bounds(), viewport)
        {
            shell.publish(Message::CanvasFocusLost);
        }
        self.content
            .as_widget_mut()
            .update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(tree, layout, renderer, viewport, translation)
    }
}

#[cfg(target_os = "macos")]
fn direct_input(event: &Event) -> Option<char> {
    use iced::keyboard::{Event as KeyEvent, Key, Modifiers};

    let Event::Keyboard(KeyEvent::KeyPressed {
        key: Key::Character(_),
        modifiers,
        text: Some(text),
        ..
    }) = event
    else {
        return None;
    };
    if !(*modifiers - Modifiers::SHIFT).is_empty() {
        return None;
    }
    text.chars().next().filter(|character| !character.is_control())
}

fn pressed_outside(
    event: &Event,
    cursor: mouse::Cursor,
    bounds: Rectangle,
    viewport: &Rectangle,
) -> bool {
    let position = match event {
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left | mouse::Button::Right)) => {
            cursor.land().position()
        }
        Event::Touch(touch::Event::FingerPressed { position, .. }) => Some(*position),
        _ => None,
    };
    position.is_some_and(|point| !bounds.contains(point) || !viewport.contains(point))
}

#[cfg(test)]
#[path = "focus_view_tests.rs"]
mod tests;

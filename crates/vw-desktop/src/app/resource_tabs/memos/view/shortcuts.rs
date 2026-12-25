use super::*;
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, clipboard::Kind, layout, renderer};
use iced::{Event, Rectangle, Renderer, Size, keyboard, mouse};

// A text input strips tabs and newlines before its on_paste callback. Inspect
// the original clipboard here, before dispatching the event to the editor.
pub(super) enum Shortcuts {
    TextSelection {
        visible: bool,
    },
    Sheet {
        multiple: bool,
        cell_editable: bool,
        enabled: bool,
    },
    #[cfg(not(target_arch = "wasm32"))]
    Preview {
        index: usize,
    },
}

#[derive(Default)]
struct Focus {
    inside: bool,
}

impl Widget<Message, Theme, Renderer> for Shortcuts {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Focus>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Focus::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        let focus = tree.state.downcast_mut::<Focus>();
        if matches!(event, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))) {
            focus.inside = cursor.is_over(layout.bounds());
        }
        if let Self::TextSelection { visible } = self {
            match event {
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                    if std::mem::take(&mut focus.inside) =>
                {
                    if let Some(point) = cursor.position_in(layout.bounds()) {
                        shell.publish(send(Action::SelectionBar(Some(point))));
                    }
                }
                Event::Window(iced::window::Event::Unfocused) if *visible => {
                    shell.publish(send(Action::SelectionBar(None)));
                }
                _ => {}
            }
            return;
        }
        let Event::Keyboard(keyboard::Event::KeyPressed { key, physical_key, modifiers, .. }) =
            event
        else {
            return;
        };
        if matches!(self, Self::Sheet { enabled: false, .. })
            || !focus.inside
            || shell.is_event_captured()
            || !modifiers.command()
            || modifiers.alt()
        {
            return;
        }
        let action = match (self, key.to_latin(*physical_key)) {
            #[cfg(not(target_arch = "wasm32"))]
            (Self::Preview { index }, Some('v')) if !modifiers.shift() => {
                Action::Files(note_files::Action::Paste(*index, None))
            }
            (Self::Sheet { multiple, cell_editable, .. }, Some('c'))
                if *multiple || !*cell_editable =>
            {
                Action::CopyCells
            }
            (Self::Sheet { multiple, cell_editable, .. }, Some('v')) => {
                let Some(text) = clipboard.read(Kind::Standard) else { return };
                if text.is_empty()
                    || (!*multiple && *cell_editable && !text.contains(['\t', '\r', '\n']))
                {
                    return;
                }
                Action::PasteCells(text)
            }
            _ => return,
        };
        shell.publish(send(action));
        shell.capture_event();
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }
}

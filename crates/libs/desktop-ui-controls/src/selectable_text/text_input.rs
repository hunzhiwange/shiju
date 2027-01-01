use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer, text};
use iced::widget::{TextInput, text_editor, text_input};
use iced::{
    Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, keyboard, mouse, window,
};

use super::markdown_selection::TextMenuOverlay;
use crate::text_editor_context_menu::{InputAction, editor_note_text, input_menu};

pub fn with_text_input_menu<'a, Message: Clone + 'a>(
    input: TextInput<'a, Message>,
    value: &'a str,
    on_input: fn(String) -> Message,
    on_submit: Message,
    i18n: desktop_i18n::I18n,
) -> Element<'a, Message> {
    Element::new(MenuInput {
        input: input.on_input(on_input).on_submit(on_submit.clone()).into(),
        field: Field::Single { value, on_input, on_submit },
        i18n,
        menu: None,
    })
}

pub fn with_text_area_menu<'a, Message: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    content: &'a text_editor::Content,
    input: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    Element::new(MenuInput {
        input: input.into(),
        field: Field::Multi { content, selection_only: false },
        i18n,
        menu: None,
    })
}

// Provider and connection declarations may include credentials. Only offer
// explicitly selected text in these fields.
pub fn with_config_editor_menu<'a, Message: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    content: &'a text_editor::Content,
    input: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    Element::new(MenuInput {
        input: input.into(),
        field: Field::Multi { content, selection_only: true },
        i18n,
        menu: None,
    })
}

pub fn with_read_only_menu<'a, Message: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    value: std::borrow::Cow<'a, str>,
    input: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    Element::new(MenuInput { input: input.into(), field: Field::ReadOnly(value), i18n, menu: None })
}

enum Field<'a, Message> {
    ReadOnly(std::borrow::Cow<'a, str>),
    Single { value: &'a str, on_input: fn(String) -> Message, on_submit: Message },
    Multi { content: &'a text_editor::Content, selection_only: bool },
}

struct MenuInput<'a, Message> {
    input: Element<'a, Message>,
    field: Field<'a, Message>,
    i18n: desktop_i18n::I18n,
    menu: Option<Element<'static, InputAction>>,
}

#[derive(Default)]
struct MenuState {
    request: Option<(Vector, bool)>,
    menu_tree: Option<Tree>,
    modifiers: keyboard::Modifiers,
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for MenuInput<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<MenuState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(MenuState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.input)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.children[0].diff(self.input.as_widget());
    }

    fn size(&self) -> Size<Length> {
        self.input.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.input.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.input.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let input = &mut tree.children[0];
        self.input.as_widget_mut().operate(input, layout, renderer, operation);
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
        let input = &mut tree.children[0];
        let state = tree.state.downcast_mut::<MenuState>();
        if let Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) = event {
            state.modifiers = *modifiers;
        }
        let secondary =
            matches!(event, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)))
                || (cfg!(target_os = "macos")
                    && state.modifiers.control()
                    && matches!(
                        event,
                        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                    ));
        if secondary
            && let Some(bounds) = layout.bounds().intersection(viewport)
            && let Some(position) = cursor.position_over(bounds)
        {
            let selected = match &self.field {
                Field::Single { value, .. } => {
                    let editor = input.state.downcast_mut::<Editor>();
                    if !editor.is_focused() {
                        editor.focus();
                    }
                    editor.cursor().selection(&text_input::Value::new(value)).is_some()
                }
                Field::ReadOnly(text) => !text.is_empty(),
                Field::Multi { content, .. } => content.selection().is_some_and(|s| !s.is_empty()),
            };
            state.request = Some((position - layout.position(), selected));
            state.menu_tree = None;
            self.menu = None;
            shell.invalidate_layout();
            shell.request_redraw();
            shell.capture_event();
            return;
        }
        // Submit on press, before the clicked row handles its release.
        let press = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left | mouse::Button::Right))
                | Event::Touch(iced::touch::Event::FingerPressed { .. })
        );
        if press
            && state.request.is_none()
            && !cursor.is_over(layout.bounds())
            && let Field::Single { on_submit, .. } = &self.field
            && input.state.downcast_ref::<Editor>().is_focused()
        {
            input.state.downcast_mut::<Editor>().unfocus();
            shell.publish(on_submit.clone());
        }
        if matches!(
            event,
            Event::Keyboard(keyboard::Event::KeyPressed { .. })
                | Event::Window(window::Event::Unfocused)
        ) && state.request.take().is_some()
        {
            shell.invalidate_layout();
            shell.request_redraw();
        }
        self.input
            .as_widget_mut()
            .update(input, event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let state = tree.state.downcast_mut::<MenuState>();
        let Some((offset, selected)) = state.request else {
            return self.input.as_widget_mut().overlay(
                &mut tree.children[0],
                layout,
                renderer,
                viewport,
                translation,
            );
        };
        let single = matches!(self.field, Field::Single { .. });
        let allow_notes = selected
            || matches!(
                &self.field,
                Field::Multi { content, selection_only: false } if !content.is_empty()
            );
        let menu =
            self.menu.get_or_insert_with(|| input_menu(self.i18n, selected, single, allow_notes));
        let menu_tree = state.menu_tree.get_or_insert_with(|| Tree::new(&*menu));
        let input = &mut tree.children[0];
        let field = &self.field;
        Some(overlay::Element::new(Box::new(TextMenuOverlay {
            content: menu,
            tree: menu_tree,
            anchor: layout.position() + offset + translation,
            request: &mut state.request,
            dispatch: Box::new(move |action, _, clipboard, shell| {
                let text = match field {
                    Field::Single { on_input, value, .. } => {
                        let editor = input.state.downcast_mut::<Editor>();
                        if let Some(changed) = edit(action, editor, value, clipboard) {
                            shell.publish(on_input(changed));
                        }
                        return;
                    }
                    Field::ReadOnly(text) => Some(text.to_string()),
                    Field::Multi { content, selection_only: false }
                        if matches!(action, InputAction::AddNote(_)) =>
                    {
                        Some(editor_note_text(content))
                    }
                    Field::Multi { content, .. } => content.selection(),
                };
                let Some(text) = text else { return };
                match action {
                    InputAction::Copy => {
                        clipboard.write(iced::advanced::clipboard::Kind::Standard, text)
                    }
                    InputAction::AddNote(target) => target.submit(text),
                    _ => unreachable!("only single-line inputs have editing actions"),
                }
            }),
        })))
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
        self.input.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.input.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
}

type Editor = text_input::State<<Renderer as text::Renderer>::Paragraph>;

fn edit(
    action: InputAction,
    editor: &mut Editor,
    name: &str,
    clipboard: &mut dyn Clipboard,
) -> Option<String> {
    use iced::advanced::clipboard::Kind;
    use text_input::cursor::State;

    let mut value = text_input::Value::new(name);
    let cursor = editor.cursor();
    match action {
        InputAction::AddNote(target) => {
            let (start, end) = cursor.selection(&value)?;
            target.submit(value.select(start, end).to_string());
            return None;
        }
        InputAction::SelectAll => {
            editor.select_all();
            return None;
        }
        InputAction::Copy | InputAction::Cut => {
            let (start, end) = cursor.selection(&value)?;
            clipboard.write(Kind::Standard, value.select(start, end).to_string());
            if matches!(action, InputAction::Copy) {
                return None;
            }
            value.remove_many(start, end);
            editor.move_cursor_to(start);
        }
        InputAction::Paste => {
            let text: String =
                clipboard.read(Kind::Standard)?.chars().filter(|c| !c.is_control()).collect();
            if text.is_empty() {
                return None;
            }
            let start = match cursor.state(&value) {
                State::Index(index) => index,
                State::Selection { start, end } => {
                    value.remove_many(start.min(end), start.max(end));
                    start.min(end)
                }
            };
            let pasted = text_input::Value::new(&text);
            editor.move_cursor_to(start + pasted.len());
            value.insert_many(start, pasted);
        }
    }
    Some(value.to_string())
}

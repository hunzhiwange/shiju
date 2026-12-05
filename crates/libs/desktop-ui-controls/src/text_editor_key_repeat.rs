//! Share native editing-key repeat without replacing a text editor's key bindings.

use iced::advanced::text::highlighter::PlainText;
use iced::widget::{TextEditor, text_editor};
use text_editor::{Binding, KeyPress};

pub fn repeatable_text_editor<'a, Message: Clone + 'a>(
    content: &'a text_editor::Content,
) -> TextEditor<'a, PlainText, Message> {
    text_editor(content)
        .key_binding(repeatable_text_editor_binding(content, Binding::from_key_press))
}

/// Apply repeat around the caller's existing key binding, including its default fallback.
pub fn repeatable_text_editor_binding<'a, Message: 'a>(
    content: &'a text_editor::Content,
    binding: impl Fn(KeyPress) -> Option<Binding<Message>> + 'a,
) -> impl Fn(KeyPress) -> Option<Binding<Message>> + 'a {
    // Iced rebuilds its view between repeats. The borrowed editing buffer identifies the target.
    #[cfg(not(target_arch = "wasm32"))]
    let editor_id = std::ptr::from_ref(content).addr();
    #[cfg(target_arch = "wasm32")]
    let _ = content;

    move |press| {
        #[cfg(target_arch = "wasm32")]
        {
            // The browser owns held keys and edit events from virtual keyboards.
            binding(press)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            use iced::keyboard::{self, Key, key::Named};
            use iced_winit::text_edit_repeat;
            let focused = matches!(press.status, text_editor::Status::Focused { .. });

            if let Some((
                target,
                keyboard::Event::KeyPressed {
                    key,
                    modified_key,
                    physical_key,
                    modifiers,
                    text,
                    ..
                },
            )) = text_edit_repeat::routed_key(&press.key)
            {
                if target != editor_id || !focused {
                    return None;
                }
                let replay = KeyPress {
                    key,
                    modified_key,
                    physical_key,
                    modifiers,
                    text,
                    status: press.status,
                };
                let action = binding(replay).filter(is_repeatable)?;
                text_edit_repeat::accept_repeat(editor_id);
                return Some(action);
            }

            let should_repeat = focused
                && press.modifiers.is_empty()
                && matches!(
                    &press.key,
                    Key::Named(
                        Named::Backspace | Named::Delete | Named::ArrowLeft | Named::ArrowRight
                    ),
                );
            let physical_key = press.physical_key;
            let action = binding(press)?;
            if should_repeat && is_repeatable(&action) {
                text_edit_repeat::accept_press(editor_id, physical_key);
            }
            Some(action)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn is_repeatable<Message>(binding: &Binding<Message>) -> bool {
    matches!(
        binding,
        Binding::Backspace
            | Binding::Delete
            | Binding::Move(text_editor::Motion::Left | text_editor::Motion::Right)
    )
}

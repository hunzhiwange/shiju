//! Native hold-to-repeat for text editors that opt in through their key binding.

use crate::core::Event;
use crate::core::keyboard::{
    self, Key, Location, Modifiers,
    key::{Named, NativeCode, Physical},
};
use crate::core::time::{Duration, Instant};
use crate::core::{input_method, mouse, window};
use std::cell::RefCell;

const INITIAL_DELAY: Duration = Duration::from_millis(250);
const REPEAT_INTERVAL: Duration = Duration::from_millis(20);

struct HeldKey {
    editor: usize,
    key: keyboard::Event,
    next_repeat: Instant,
}

enum Dispatch {
    Press {
        physical: Physical,
        editor: Option<usize>,
    },
    Repeat {
        editor: usize,
        key: keyboard::Event,
        accepted: bool,
    },
}

thread_local! {
    // Only set while this window's synchronous Iced update is running.
    static DISPATCH: RefCell<Option<Dispatch>> = const { RefCell::new(None) };
}

/// Opt in to repeating an initial physical key press handled by this editor.
pub fn accept_press(editor_id: usize, physical_key: Physical) {
    DISPATCH.with_borrow_mut(|dispatch| {
        if let Some(Dispatch::Press {
            physical,
            editor,
        }) = dispatch
            && *physical == physical_key
        {
            *editor = Some(editor_id);
        }
    });
}

/// Decode a routed repeat probe. The returned editor is the only allowed recipient.
pub fn routed_key(key: &Key) -> Option<(usize, keyboard::Event)> {
    if *key != Key::Unidentified {
        return None;
    }
    DISPATCH.with_borrow(|dispatch| match dispatch {
        Some(Dispatch::Repeat {
            editor,
            key,
            ..
        }) => Some((*editor, key.clone())),
        _ => None,
    })
}

/// Report that the original editor handled the routed key.
pub fn accept_repeat(editor_id: usize) {
    DISPATCH.with_borrow_mut(|dispatch| {
        if let Some(Dispatch::Repeat {
            editor,
            accepted,
            ..
        }) = dispatch
            && *editor == editor_id
        {
            *accepted = true;
        }
    });
}

#[derive(Default)]
pub(crate) struct TextEditRepeat {
    held: Option<HeldKey>,
    composing: bool,
}

impl TextEditRepeat {
    pub(crate) fn next_repeat(&self) -> Option<Instant> {
        self.held.as_ref().map(|held| held.next_repeat)
    }

    pub(crate) fn observe(&mut self, event: &Event) -> bool {
        if interrupts_repeat(event) {
            self.held = None;
        }
        match event {
            Event::InputMethod(input_method::Event::Preedit(text, _)) => {
                self.composing = !text.is_empty();
            }
            Event::InputMethod(_) | Event::Window(window::Event::Unfocused) => {
                self.composing = false
            }
            _ => {}
        }
        !matches!(
            (event, &self.held),
            (
                Event::Keyboard(keyboard::Event::KeyPressed { physical_key, repeat: true, .. }),
                Some(HeldKey { key: keyboard::Event::KeyPressed { physical_key: held_key, .. }, .. }),
            ) if physical_key == held_key
        )
    }

    pub(crate) fn dispatch<R>(
        &mut self,
        events: &[Event],
        update: impl FnOnce() -> R,
    ) -> R {
        let Some(Event::Keyboard(
            key @ keyboard::Event::KeyPressed {
                key:
                    Key::Named(
                        Named::Backspace
                        | Named::Delete
                        | Named::ArrowLeft
                        | Named::ArrowRight,
                    ),
                physical_key: physical @ Physical::Code(_),
                modifiers,
                repeat: false,
                ..
            },
        )) = events.iter().rev().find(|event| interrupts_repeat(event))
        else {
            return update();
        };
        if self.composing || !modifiers.is_empty() {
            return update();
        }

        DISPATCH.set(Some(Dispatch::Press {
            physical: *physical,
            editor: None,
        }));
        let result = update();
        if let Some(Dispatch::Press {
            editor: Some(editor),
            ..
        }) = DISPATCH.take()
        {
            self.held = Some(HeldKey {
                editor,
                key: key.clone(),
                next_repeat: Instant::now() + INITIAL_DELAY,
            });
        }
        result
    }

    pub(crate) fn repeat<R>(
        &mut self,
        now: Instant,
        update: impl FnOnce(Event) -> R,
    ) -> R {
        let held = self.held.as_mut().expect("repeat is due");
        DISPATCH.set(Some(Dispatch::Repeat {
            editor: held.editor,
            key: held.key.clone(),
            accepted: false,
        }));
        // The probe travels through modal/overlay input routing. Other widgets see an unbound key.
        let result = update(Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Unidentified,
            modified_key: Key::Unidentified,
            physical_key: Physical::Unidentified(NativeCode::Unidentified),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
            repeat: true,
        }));
        if matches!(
            DISPATCH.take(),
            Some(Dispatch::Repeat {
                accepted: true,
                ..
            })
        ) {
            held.next_repeat = now + REPEAT_INTERVAL;
        } else {
            self.held = None;
        }
        result
    }
}

fn interrupts_repeat(event: &Event) -> bool {
    matches!(
        event,
        Event::Keyboard(
            keyboard::Event::KeyPressed {
                repeat: false,
                ..
            } | keyboard::Event::KeyReleased { .. }
                | keyboard::Event::ModifiersChanged(_)
        ) | Event::InputMethod(_)
            | Event::Mouse(mouse::Event::ButtonPressed(_))
            | Event::Touch(crate::core::touch::Event::FingerPressed { .. })
            | Event::Window(window::Event::Unfocused)
    )
}

#[cfg(test)]
#[path = "text_edit_repeat_tests.rs"]
mod tests;

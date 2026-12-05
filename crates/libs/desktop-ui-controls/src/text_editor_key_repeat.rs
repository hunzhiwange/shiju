//! Terminal-style keyboard repeat for editable text widgets.

use iced::advanced::{InputMethod, Shell};
use iced::keyboard::{
    self, Key,
    key::{Named, Physical},
};
use iced::time::{Duration, Instant};
use iced::{Event, mouse, window};

const INITIAL_DELAY: Duration = Duration::from_millis(250);
const REPEAT_INTERVAL: Duration = Duration::from_millis(20);

#[derive(Default)]
pub struct TextEditorKeyRepeat {
    held: Option<HeldKey>,
}

struct HeldKey {
    physical_key: Physical,
    event: Event,
    next_repeat: Instant,
}

impl TextEditorKeyRepeat {
    pub fn update<Message>(
        &mut self,
        event: &Event,
        shell: &mut Shell<'_, Message>,
        mut update_editor: impl FnMut(&Event, &mut Shell<'_, Message>),
    ) {
        // The browser's IME proxy also forwards edit events from virtual keyboards.
        if cfg!(target_arch = "wasm32") {
            update_editor(event, shell);
            return;
        }

        use keyboard::Event::{KeyPressed, KeyReleased, ModifiersChanged};
        match event {
            Event::Keyboard(KeyPressed { physical_key, repeat: true, .. })
                if self.is_held(physical_key) =>
            {
                shell.capture_event();
                return;
            }
            Event::Keyboard(KeyReleased { physical_key, .. }) if self.is_held(physical_key) => {
                self.held = None;
            }
            Event::Keyboard(KeyPressed { repeat: false, .. } | ModifiersChanged(_))
            | Event::InputMethod(_)
            | Event::Mouse(mouse::Event::ButtonPressed(_))
            | Event::Window(window::Event::Unfocused) => self.held = None,
            _ => {}
        }

        if let Event::Keyboard(KeyPressed {
            key: Key::Named(Named::Backspace | Named::Delete | Named::ArrowLeft | Named::ArrowRight),
            physical_key: physical_key @ Physical::Code(_),
            modifiers,
            repeat: false,
            ..
        }) = event
            && modifiers.is_empty()
        {
            let mut messages = Vec::new();
            let mut press = Shell::new(&mut messages);
            update_editor(event, &mut press);
            if press.is_event_captured() && !press.is_empty() {
                let next_repeat = Instant::now() + INITIAL_DELAY;
                self.held = Some(HeldKey {
                    physical_key: *physical_key,
                    event: event.clone(),
                    next_repeat,
                });
                shell.request_redraw_at(next_repeat);
            }
            shell.merge(press, |message| message);
            return;
        }

        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && let Some(held) = &mut self.held
        {
            let mut messages = Vec::new();
            let mut frame = Shell::new(&mut messages);
            update_editor(event, &mut frame);
            let can_repeat = match frame.input_method() {
                InputMethod::Enabled { preedit, .. } => {
                    preedit.as_ref().is_none_or(|preedit| preedit.content.is_empty())
                }
                InputMethod::Disabled => false,
            };
            shell.merge(frame, |message| message);
            if !can_repeat {
                self.held = None;
                return;
            }

            if *now >= held.next_repeat {
                let mut repeated = Vec::new();
                update_editor(&held.event, &mut Shell::new(&mut repeated));
                if repeated.is_empty() {
                    self.held = None;
                    return;
                }
                // A synthetic keyboard event should not capture the window redraw.
                for message in repeated {
                    shell.publish(message);
                }
                held.next_repeat = *now + REPEAT_INTERVAL;
            }
            shell.request_redraw_at(held.next_repeat);
            return;
        }

        update_editor(event, shell);
    }

    fn is_held(&self, physical_key: &Physical) -> bool {
        self.held.as_ref().is_some_and(|held| &held.physical_key == physical_key)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "text_editor_key_repeat_tests.rs"]
mod tests;

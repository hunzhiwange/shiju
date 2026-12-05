use super::*;
use iced::Rectangle;
use iced::keyboard::key::Code;

fn press(key: Named, code: Code, repeat: bool) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(key),
        modified_key: Key::Named(key),
        physical_key: Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat,
    })
}

fn dispatch(repeat: &mut TextEditorKeyRepeat, event: Event, focused: bool) -> (Vec<Named>, bool) {
    let mut messages = Vec::new();
    let mut shell = Shell::new(&mut messages);
    repeat.update(&event, &mut shell, |event, shell| match event {
        Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(key), .. }) if focused => {
            shell.publish(*key);
            shell.capture_event();
        }
        Event::Window(window::Event::RedrawRequested(_)) if focused => {
            shell.request_input_method(&InputMethod::<String>::Enabled {
                cursor: Rectangle::default(),
                purpose: Default::default(),
                preedit: None,
            });
        }
        _ => {}
    });
    let captured = shell.is_event_captured();
    (messages, captured)
}

#[test]
fn editing_keys_repeat_on_frames_and_stop_on_release() {
    for (key, code) in [
        (Named::Backspace, Code::Backspace),
        (Named::Delete, Code::Delete),
        (Named::ArrowLeft, Code::ArrowLeft),
        (Named::ArrowRight, Code::ArrowRight),
    ] {
        let mut repeat = TextEditorKeyRepeat::default();
        assert_eq!(dispatch(&mut repeat, press(key, code, false), true), (vec![key], true));
        assert_eq!(dispatch(&mut repeat, press(key, code, true), true), (vec![], true));
        let due = repeat.held.as_ref().unwrap().next_repeat;
        let frame = |now| Event::Window(window::Event::RedrawRequested(now));
        assert_eq!(dispatch(&mut repeat, frame(due - REPEAT_INTERVAL), true), (vec![], false));
        assert_eq!(dispatch(&mut repeat, frame(due), true), (vec![key], false));
        assert_eq!(dispatch(&mut repeat, frame(due + REPEAT_INTERVAL), true), (vec![key], false));

        let release = Event::Keyboard(keyboard::Event::KeyReleased {
            key: Key::Named(key),
            modified_key: Key::Named(key),
            physical_key: Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
        });
        dispatch(&mut repeat, release, true);
        assert_eq!(dispatch(&mut repeat, frame(due + REPEAT_INTERVAL * 2), true), (vec![], false));
    }
}

#[test]
fn repeat_does_not_start_unfocused_and_stops_when_focus_moves() {
    let mut repeat = TextEditorKeyRepeat::default();
    let backspace = || press(Named::Backspace, Code::Backspace, false);
    dispatch(&mut repeat, backspace(), false);
    assert!(repeat.held.is_none());
    dispatch(&mut repeat, backspace(), true);
    let due = repeat.held.as_ref().unwrap().next_repeat;

    assert_eq!(
        dispatch(&mut repeat, Event::Window(window::Event::RedrawRequested(due)), false),
        (vec![], false),
    );
    assert!(repeat.held.is_none());
}

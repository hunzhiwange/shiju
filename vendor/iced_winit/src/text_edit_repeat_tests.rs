use super::*;
use crate::core::keyboard::key::Code;

fn press(key: Named, code: Code, repeat: bool) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(key),
        modified_key: Key::Named(key),
        physical_key: Physical::Code(code),
        location: Location::Standard,
        modifiers: Modifiers::empty(),
        text: None,
        repeat,
    })
}

fn arm(repeat: &mut TextEditRepeat, key: Named, code: Code) -> Instant {
    let initial_press = press(key, code, false);
    assert!(repeat.observe(&initial_press));
    repeat
        .dispatch(&[initial_press], || accept_press(17, Physical::Code(code)));
    repeat.next_repeat().expect("focused editor accepted press")
}

#[test]
fn repeat_uses_the_original_editor_and_keeps_the_chat_cadence() {
    for (key, code) in [
        (Named::Backspace, Code::Backspace),
        (Named::Delete, Code::Delete),
        (Named::ArrowLeft, Code::ArrowLeft),
        (Named::ArrowRight, Code::ArrowRight),
    ] {
        let mut state = TextEditRepeat::default();
        let before = Instant::now();
        let due = arm(&mut state, key, code);
        assert!(due >= before + Duration::from_millis(250));
        assert!(!state.observe(&press(key, code, true)));

        for now in [due, due + REPEAT_INTERVAL] {
            state.repeat(now, |probe| {
                let Event::Keyboard(keyboard::Event::KeyPressed {
                    key: probe_key,
                    ..
                }) = probe
                else {
                    panic!("expected a probe key");
                };
                assert_eq!(probe_key, Key::Unidentified);
                let Event::Keyboard(original) = press(key, code, false) else {
                    unreachable!()
                };
                assert_eq!(routed_key(&probe_key), Some((17, original)));
                accept_repeat(17);
            });
            assert_eq!(
                state.next_repeat(),
                Some(now + Duration::from_millis(20))
            );
        }
    }
}

#[test]
fn repeat_stops_when_an_overlay_blocks_the_editor_or_focus_moves() {
    let mut state = TextEditRepeat::default();
    let due = arm(&mut state, Named::Backspace, Code::Backspace);
    state.repeat(due, |_| accept_repeat(42));
    assert_eq!(state.next_repeat(), None);

    let due = arm(&mut state, Named::Backspace, Code::Backspace);
    state.repeat(due, |_| {});
    assert_eq!(state.next_repeat(), None);
}

#[test]
fn release_and_ime_events_cancel_before_widget_routing() {
    let mut state = TextEditRepeat::default();
    arm(&mut state, Named::Delete, Code::Delete);
    let release = Event::Keyboard(keyboard::Event::KeyReleased {
        key: Key::Named(Named::Delete),
        modified_key: Key::Named(Named::Delete),
        physical_key: Physical::Code(Code::Delete),
        location: Location::Standard,
        modifiers: Modifiers::empty(),
    });
    assert!(state.observe(&release));
    assert_eq!(state.next_repeat(), None);
    state.dispatch(
        &[press(Named::Delete, Code::Delete, false), release],
        || {
            accept_press(17, Physical::Code(Code::Delete));
        },
    );
    assert_eq!(state.next_repeat(), None);

    arm(&mut state, Named::ArrowLeft, Code::ArrowLeft);
    assert!(state.observe(&Event::InputMethod(input_method::Event::Preedit(
        "中".into(),
        None
    ))));
    assert_eq!(state.next_repeat(), None);
    state.dispatch(&[press(Named::ArrowLeft, Code::ArrowLeft, false)], || {
        accept_press(17, Physical::Code(Code::ArrowLeft));
    });
    assert_eq!(state.next_repeat(), None);
    assert!(state.observe(&press(Named::ArrowLeft, Code::ArrowLeft, true)));
}

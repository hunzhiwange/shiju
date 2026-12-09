use super::pressed_outside;
use iced::{Event, Point, Rectangle, Size, mouse, touch};

#[test]
fn only_a_press_outside_visible_editor_content_blurs_it() {
    let bounds = Rectangle::new(Point::new(10.0, 10.0), Size::new(100.0, 100.0));
    let viewport = Rectangle::new(Point::ORIGIN, Size::new(100.0, 100.0));
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let inside = mouse::Cursor::Available(Point::new(30.0, 30.0));
    let outside = mouse::Cursor::Available(Point::new(5.0, 5.0));
    let clipped = mouse::Cursor::Available(Point::new(105.0, 30.0));

    assert!(!pressed_outside(&press, inside, bounds, &viewport));
    assert!(pressed_outside(&press, outside, bounds, &viewport));
    assert!(pressed_outside(&press, clipped, bounds, &viewport));
    assert!(!pressed_outside(&press, mouse::Cursor::Unavailable, bounds, &viewport));
    assert!(!pressed_outside(&Event::Mouse(mouse::Event::CursorLeft), outside, bounds, &viewport));

    let touch =
        Event::Touch(touch::Event::FingerPressed { id: touch::Finger(0), position: Point::ORIGIN });
    assert!(pressed_outside(&touch, mouse::Cursor::Unavailable, bounds, &viewport));
}

#[cfg(target_os = "macos")]
#[test]
fn direct_typing_recovers_from_stale_composition_without_switching_tabs() {
    use super::Editor;
    use iced::advanced::renderer::Headless;
    use iced::advanced::{Layout, Shell, clipboard, layout, widget::Tree};
    use iced::{Font, Renderer, keyboard};
    use iced_code_editor::Message;

    let renderer = iced::futures::executor::block_on(Renderer::new(
        Font::DEFAULT,
        14.0.into(),
        Some("tiny-skia"),
    ))
    .expect("headless renderer");
    let mut editor = Editor::new("", "txt");
    let _ = editor.update_input(&Message::MouseClick(Point::new(100.0, 10.0)));
    let _ = editor.update_input(&Message::ImePreedit("ni".into(), Some(0..2)));
    let key = keyboard::Key::Character("a".into());
    let event = Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Code(keyboard::key::Code::KeyA),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: Some("a".into()),
        repeat: false,
    });

    let mut messages = Vec::new();
    let size = Size::new(400.0, 300.0);
    {
        let mut view = super::view(&editor);
        let mut tree = Tree::new(&view);
        let node = view.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, size),
        );
        view.as_widget_mut().update(
            &mut tree,
            &event,
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
            &Rectangle::with_size(size),
        );
    }

    assert!(matches!(messages.as_slice(), [Message::ImeClosed, Message::CharacterInput('a')]));
    for message in messages {
        let _ = editor.update_input(&message);
    }
    assert_eq!(editor.content(), "a");
    assert!(!editor.composing);
    editor.lose_focus();
}

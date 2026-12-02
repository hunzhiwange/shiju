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

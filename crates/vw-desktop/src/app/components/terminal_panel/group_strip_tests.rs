use super::*;
use crate::app::components::terminal_panel::group_tab;
use crate::app::message::TerminalMessage;
use iced::advanced::{clipboard, renderer::Headless};
use iced::mouse::{Button, Cursor, Event as Mouse};
use iced::{Font, Pixels};
use iced_runtime::UserInterface;

#[tokio::test]
async fn drag_moves_one_group_without_selecting_it_and_preserves_normal_clicks() {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let instance = Id::unique();
    let ids = [8, 3, 5];
    let mut cache = Default::default();
    let mut send = |event, x| {
        let tabs = ids
            .iter()
            .map(|&id| {
                group_tab(
                    "repo".into(),
                    id == 8,
                    Message::Terminal(TerminalMessage::SelectGroup(id)),
                    Some(Message::Terminal(TerminalMessage::CloseGroup(id))),
                    "Close",
                    Vec::new,
                    move |point| Message::Terminal(TerminalMessage::GroupMenuOpen(id, point)),
                )
            })
            .collect();
        let strip = group_strip(&instance, &ids, tabs, "More", |source, target| {
            Message::Terminal(TerminalMessage::MoveGroup(source, target))
        });
        let mut ui = UserInterface::build(
            strip,
            Size::new(360.0, GROUP_TAB_HEIGHT),
            std::mem::take(&mut cache),
            &mut renderer,
        );
        let cursor = Cursor::Available(Point::new(x, 15.0));
        let mut messages = Vec::new();
        let _ = ui.update(&[event], cursor, &mut renderer, &mut clipboard::Null, &mut messages);
        for theme in [Theme::Light, Theme::Dark] {
            ui.draw(&mut renderer, &theme, &renderer::Style::default(), cursor);
        }
        cache = ui.into_cache();
        messages
    };
    let press = || Event::Mouse(Mouse::ButtonPressed(Button::Left));
    let release = || Event::Mouse(Mouse::ButtonReleased(Button::Left));
    let motion = |x| Event::Mouse(Mouse::CursorMoved { position: Point::new(x, 15.0) });
    for (from, to, source, target) in [(25.0, 230.0, 8, 5), (230.0, 25.0, 5, 8)] {
        assert!(send(press(), from).is_empty());
        assert!(send(motion(to), to).is_empty());
        assert!(matches!(
            send(release(), to).as_slice(),
            [Message::Terminal(TerminalMessage::MoveGroup(a, b))] if (*a, *b) == (source, target)
        ));
    }

    assert!(send(press(), 130.0).is_empty());
    assert!(send(motion(132.0), 132.0).is_empty());
    assert!(matches!(
        send(release(), 132.0).as_slice(),
        [Message::Terminal(TerminalMessage::SelectGroup(3))]
    ));
    assert!(send(press(), 86.0).is_empty());
    assert!(matches!(
        send(release(), 86.0).as_slice(),
        [Message::Terminal(TerminalMessage::CloseGroup(8))]
    ));
    assert!(send(press(), 25.0).is_empty());
    assert!(send(motion(230.0), 230.0).is_empty());
    assert!(send(Event::Window(window::Event::Unfocused), 230.0).is_empty());
    assert!(send(release(), 230.0).is_empty());
    assert!(matches!(
        send(Event::Mouse(Mouse::ButtonPressed(Button::Right)), 230.0).as_slice(),
        [Message::Terminal(TerminalMessage::GroupMenuOpen(5, _))]
    ));
}

#[test]
fn drag_excludes_close_slot_and_overflow_trigger() {
    let child =
        |x, w| layout::Node::new(Size::new(w, GROUP_TAB_HEIGHT)).move_to(Point::new(x, 0.0));
    let node = layout::Node::with_children(
        Size::new(250.0, GROUP_TAB_HEIGHT),
        vec![child(0.0, 120.0), child(124.0, 88.0), child(216.0, 30.0)],
    );
    let layout = Layout::new(&node);
    let point = |x| Point::new(x, 15.0);
    assert_eq!(title_at(layout, 2, Some(0), point(100.0)), None);
    assert_eq!(title_at(layout, 2, Some(0), point(228.0)), None);
    assert_eq!(destination(layout, 2, 0, Cursor::Available(point(160.0))), Some(0));
    assert_eq!(destination(layout, 2, 0, Cursor::Available(point(175.0))), Some(1));
    assert_eq!(destination(layout, 2, 0, Cursor::Available(point(225.0))), None);
    assert_eq!(destination(layout, 2, 1, Cursor::Unavailable), None);
}

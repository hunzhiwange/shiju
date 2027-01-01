use super::*;
use crate::app::components::terminal_panel::group_tab;
use crate::app::message::TerminalMessage;
use iced::advanced::{clipboard, renderer::Headless};
use iced::mouse::{Button, Cursor, Event as Mouse};
use iced::{Font, Pixels};
use iced_runtime::UserInterface;

async fn group_strip_events(ids: &[u64]) -> impl FnMut(Event, f32) -> Vec<Message> + '_ {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let mut instance = Id::unique();
    let mut selected = 8;
    let mut cache = Default::default();
    move |event, x| {
        let tabs = ids
            .iter()
            .map(|&id| {
                group_tab(
                    "repo".into(),
                    id == selected,
                    Message::Terminal(Box::new(TerminalMessage::SelectGroup(id))),
                    (ids.len() > 1).then_some(Message::Terminal(Box::new(TerminalMessage::CloseGroup(id)))),
                    "Close",
                    Vec::new,
                    move |point| Message::Terminal(Box::new(TerminalMessage::GroupMenuOpen(id, point))),
                )
            })
            .collect();
        let strip = group_strip(
            &instance,
            ids,
            tabs,
            "More",
            Message::Terminal(Box::new(TerminalMessage::NewGroup)),
            |source, target| Message::Terminal(Box::new(TerminalMessage::MoveGroup(source, target))),
        );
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
        if let [Message::Terminal(terminal)] = messages.as_slice()
            && let TerminalMessage::SelectGroup(id) = terminal.as_ref()
            && *id != selected
        {
            selected = *id;
            instance = Id::unique();
        }
        messages
    }
}

#[tokio::test]
async fn double_click_title_or_blank_creates_one_group_without_reselecting() {
    for ids in [&[8][..], &[8, 3, 5][..]] {
        let mut send = group_strip_events(ids).await;
        let mut click = |x| {
            assert!(send(Event::Mouse(Mouse::ButtonPressed(Button::Left)), x).is_empty());
            send(Event::Mouse(Mouse::ButtonReleased(Button::Left)), x)
        };
        assert!(matches!(
            click(25.0).as_slice(),
            [Message::Terminal(__inner)]
         if matches!(__inner.as_ref(), TerminalMessage::SelectGroup(8))));
        assert!(matches!(click(25.0).as_slice(), [Message::Terminal(__inner)] if matches!(__inner.as_ref(), TerminalMessage::NewGroup)));
        assert!(click(320.0).is_empty());
        assert!(matches!(click(320.0).as_slice(), [Message::Terminal(__inner)] if matches!(__inner.as_ref(), TerminalMessage::NewGroup)));
    }
}

#[tokio::test]
async fn double_click_on_an_inactive_group_title_creates_a_group_without_closing_it() {
    let mut send = group_strip_events(&[8, 3]).await;
    let mut click = || {
        assert!(send(Event::Mouse(Mouse::ButtonPressed(Button::Left)), 160.0).is_empty());
        send(Event::Mouse(Mouse::ButtonReleased(Button::Left)), 160.0)
    };
    assert!(matches!(click().as_slice(), [Message::Terminal(__inner)] if matches!(__inner.as_ref(), TerminalMessage::SelectGroup(3))));
    assert!(matches!(click().as_slice(), [Message::Terminal(__inner)] if matches!(__inner.as_ref(), TerminalMessage::NewGroup)));
}

#[tokio::test]
async fn hovered_inactive_group_closes_without_selecting_or_dragging() {
    let mut send = group_strip_events(&[8, 3]).await;
    let motion = |x| Event::Mouse(Mouse::CursorMoved { position: Point::new(x, 15.0) });
    assert!(send(motion(130.0), 130.0).is_empty());
    assert!(send(motion(192.0), 192.0).is_empty());
    assert!(send(Event::Mouse(Mouse::ButtonPressed(Button::Left)), 192.0).is_empty());
    assert!(send(motion(25.0), 25.0).is_empty());
    assert!(send(Event::Mouse(Mouse::ButtonReleased(Button::Left)), 25.0).is_empty());
    assert!(send(Event::Mouse(Mouse::ButtonPressed(Button::Left)), 192.0).is_empty());
    assert!(matches!(
        send(Event::Mouse(Mouse::ButtonReleased(Button::Left)), 192.0).as_slice(),
        [Message::Terminal(__inner)]
     if matches!(__inner.as_ref(), TerminalMessage::CloseGroup(3))));
}

#[tokio::test]
async fn drag_moves_one_group_without_selecting_it_and_preserves_normal_clicks() {
    let mut send = group_strip_events(&[8, 3, 5]).await;
    let press = || Event::Mouse(Mouse::ButtonPressed(Button::Left));
    let release = || Event::Mouse(Mouse::ButtonReleased(Button::Left));
    let motion = |x| Event::Mouse(Mouse::CursorMoved { position: Point::new(x, 15.0) });
    for (from, to, source, target) in [(25.0, 230.0, 8, 5), (230.0, 25.0, 5, 8)] {
        assert!(send(press(), from).is_empty());
        assert!(send(motion(to), to).is_empty());
        assert!(matches!(
            send(release(), to).as_slice(),
            [Message::Terminal(__inner)] if matches!(__inner.as_ref(), TerminalMessage::MoveGroup(a, b) if (*a, *b) == (source, target))));
    }

    assert!(send(press(), 86.0).is_empty());
    assert!(matches!(
        send(release(), 86.0).as_slice(),
        [Message::Terminal(__inner)]
     if matches!(__inner.as_ref(), TerminalMessage::CloseGroup(8))));
    assert!(send(press(), 130.0).is_empty());
    assert!(send(motion(132.0), 132.0).is_empty());
    assert!(matches!(
        send(release(), 132.0).as_slice(),
        [Message::Terminal(__inner)]
     if matches!(__inner.as_ref(), TerminalMessage::SelectGroup(3))));
    assert!(send(press(), 25.0).is_empty());
    assert!(send(motion(230.0), 230.0).is_empty());
    assert!(send(Event::Window(window::Event::Unfocused), 230.0).is_empty());
    assert!(send(release(), 230.0).is_empty());
    assert!(matches!(
        send(Event::Mouse(Mouse::ButtonPressed(Button::Right)), 230.0).as_slice(),
        [Message::Terminal(__inner)]
     if matches!(__inner.as_ref(), TerminalMessage::GroupMenuOpen(5, _))));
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
    let hit = |x| target_at(layout, &[(8, true), (3, true)], point(x));
    assert!(matches!(hit(100.0), Some(Target::Close(0, 8))));
    assert!(matches!(hit(195.0), Some(Target::Close(1, 3))));
    assert!(hit(228.0).is_none());
    assert_eq!(destination(layout, 2, 0, Cursor::Available(point(160.0))), Some(0));
    assert_eq!(destination(layout, 2, 0, Cursor::Available(point(175.0))), Some(1));
    assert_eq!(destination(layout, 2, 0, Cursor::Available(point(225.0))), None);
    assert_eq!(destination(layout, 2, 1, Cursor::Unavailable), None);
}

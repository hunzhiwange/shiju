use iced::advanced::clipboard::Null as NullClipboard;
use iced::advanced::renderer::{Headless, Renderer as _, Style};
use iced::advanced::{Layout, Shell, layout, widget::Tree};
use iced::widget::button;
use iced::{Event, Font, Length, Pixels, Point, Rectangle, Size, Theme, mouse};

use super::{SectionDropZoneSpec, row_drag_source, section_drop_zone};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Msg {
    Clicked,
    DragStarted,
    ZoneHovered,
    ZoneLeft,
}

#[tokio::test]
async fn row_drag_source_preserves_normal_click_and_starts_drag_past_threshold() {
    let mut renderer =
        iced::Renderer::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let bounds_size = Size::new(220.0, 30.0);
    let viewport = Rectangle::with_size(bounds_size);
    let limits = layout::Limits::new(Size::ZERO, bounds_size);

    let build = |is_source: bool, any_active: bool| {
        row_drag_source(
            button("会话行")
                .width(Length::Fill)
                .height(Length::Fixed(30.0))
                .on_press(Msg::Clicked)
                .into(),
            (!any_active).then(|| Box::new(|| Msg::DragStarted) as Box<dyn Fn() -> Msg>),
            is_source,
            any_active,
        )
    };

    // 1. Click with tiny jitter (< 5px) fires Clicked and does NOT start drag.
    let mut el = build(false, false);
    let mut tree = Tree::new(el.as_widget());
    let node = el.as_widget_mut().layout(&mut tree, &renderer, &limits);
    let mut messages = Vec::new();

    for (event, pos) in [
        (Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)), Point::new(20.0, 15.0)),
        (
            Event::Mouse(mouse::Event::CursorMoved { position: Point::new(22.0, 16.0) }),
            Point::new(22.0, 16.0),
        ),
        (Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)), Point::new(22.0, 16.0)),
    ] {
        let mut shell = Shell::new(&mut messages);
        el.as_widget_mut().update(
            &mut tree,
            &event,
            Layout::new(&node),
            mouse::Cursor::Available(pos),
            &renderer,
            &mut NullClipboard,
            &mut shell,
            &viewport,
        );
    }
    assert_eq!(messages, vec![Msg::Clicked]);

    // 2. Press and drag >= 5px starts drag, clears button press, and leaves release uncaptured.
    messages.clear();
    let mut press_shell = Shell::new(&mut messages);
    el.as_widget_mut().update(
        &mut tree,
        &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Layout::new(&node),
        mouse::Cursor::Available(Point::new(20.0, 15.0)),
        &renderer,
        &mut NullClipboard,
        &mut press_shell,
        &viewport,
    );
    let mut move_shell = Shell::new(&mut messages);
    el.as_widget_mut().update(
        &mut tree,
        &Event::Mouse(mouse::Event::CursorMoved { position: Point::new(30.0, 15.0) }),
        Layout::new(&node),
        mouse::Cursor::Available(Point::new(30.0, 15.0)),
        &renderer,
        &mut NullClipboard,
        &mut move_shell,
        &viewport,
    );
    assert_eq!(messages, vec![Msg::DragStarted]);

    let mut release_shell = Shell::new(&mut messages);
    el.as_widget_mut().update(
        &mut tree,
        &Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        Layout::new(&node),
        mouse::Cursor::Available(Point::new(30.0, 15.0)),
        &renderer,
        &mut NullClipboard,
        &mut release_shell,
        &viewport,
    );
    assert!(!release_shell.is_event_captured());
    assert_eq!(messages, vec![Msg::DragStarted]);

    // 3. Active source row reports Grabbing cursor and renders cleanly.
    let mut active_el = build(true, true);
    let mut active_tree = Tree::new(active_el.as_widget());
    let active_node = active_el.as_widget_mut().layout(&mut active_tree, &renderer, &limits);
    assert_eq!(
        active_el.as_widget().mouse_interaction(
            &active_tree,
            Layout::new(&active_node),
            mouse::Cursor::Available(Point::new(20.0, 15.0)),
            &viewport,
            &renderer,
        ),
        mouse::Interaction::Grabbing,
    );
    renderer.reset(viewport);
    active_el.as_widget().draw(
        &active_tree,
        &mut renderer,
        &Theme::Dark,
        &Style::default(),
        Layout::new(&active_node),
        mouse::Cursor::Available(Point::new(20.0, 15.0)),
        &viewport,
    );
}

#[tokio::test]
async fn section_drop_zone_emits_hover_leave_and_leaves_release_uncaptured() {
    let mut renderer =
        iced::Renderer::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let bounds_size = Size::new(220.0, 24.0);
    let viewport = Rectangle::with_size(bounds_size);
    let limits = layout::Limits::new(Size::ZERO, bounds_size);

    let mut zone = section_drop_zone(
        button("高级分区")
            .width(Length::Fill)
            .height(Length::Fixed(24.0))
            .on_press(Msg::Clicked)
            .into(),
        true,
        SectionDropZoneSpec {
            can_drop: true,
            highlighted: true,
            radius: 6.0,
            fill_bg: true,
            on_hover: Some(Box::new(|| Msg::ZoneHovered)),
            on_leave: Some(Box::new(|| Msg::ZoneLeft)),
        },
    );
    let mut tree = Tree::new(zone.as_widget());
    let node = zone.as_widget_mut().layout(&mut tree, &renderer, &limits);
    let mut messages = Vec::new();

    let mut enter_shell = Shell::new(&mut messages);
    zone.as_widget_mut().update(
        &mut tree,
        &Event::Mouse(mouse::Event::CursorMoved { position: Point::new(40.0, 12.0) }),
        Layout::new(&node),
        mouse::Cursor::Available(Point::new(40.0, 12.0)),
        &renderer,
        &mut NullClipboard,
        &mut enter_shell,
        &viewport,
    );
    assert_eq!(messages, vec![Msg::ZoneHovered]);

    let mut release_shell = Shell::new(&mut messages);
    zone.as_widget_mut().update(
        &mut tree,
        &Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        Layout::new(&node),
        mouse::Cursor::Available(Point::new(40.0, 12.0)),
        &renderer,
        &mut NullClipboard,
        &mut release_shell,
        &viewport,
    );
    assert!(!release_shell.is_event_captured());
    assert_eq!(messages, vec![Msg::ZoneHovered]);

    let mut exit_shell = Shell::new(&mut messages);
    zone.as_widget_mut().update(
        &mut tree,
        &Event::Mouse(mouse::Event::CursorMoved { position: Point::new(40.0, 80.0) }),
        Layout::new(&node),
        mouse::Cursor::Available(Point::new(40.0, 80.0)),
        &renderer,
        &mut NullClipboard,
        &mut exit_shell,
        &viewport,
    );
    assert_eq!(messages, vec![Msg::ZoneHovered, Msg::ZoneLeft]);

    for theme in [Theme::Light, Theme::Dark] {
        renderer.reset(viewport);
        zone.as_widget().draw(
            &tree,
            &mut renderer,
            &theme,
            &Style::default(),
            Layout::new(&node),
            mouse::Cursor::Available(Point::new(40.0, 12.0)),
            &viewport,
        );
    }
}

use super::{FRAME_INTERVAL, view};
use iced::advanced::{Layout, Shell, clipboard, layout, renderer::Headless, widget::Tree};
use iced::widget::{Space, column, mouse_area, scrollable};
use iced::{Element, Event, Font, Length, Pixels, Point, Rectangle, Renderer, Size, mouse, window};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Message {
    Scrolled(f32),
    Entered(usize),
}

fn diff(dragging: bool) -> Element<'static, Message> {
    let rows = column((0..12).map(|line| {
        mouse_area(Space::new().width(Length::Fill).height(20))
            .on_enter(Message::Entered(line))
            .into()
    }));
    view(
        scrollable(rows)
            .width(Length::Fill)
            .height(Length::Fill)
            .on_scroll(|viewport| Message::Scrolled(viewport.absolute_offset().y)),
        dragging,
    )
}

#[tokio::test]
async fn dragging_at_an_edge_scrolls_and_enters_new_rows_with_a_stationary_pointer() {
    let renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(13.0), Some("tiny-skia"))
        .await
        .expect("headless renderer");
    let size = Size::new(160.0, 100.0);
    let bounds = Rectangle::with_size(size);
    let now = iced::time::Instant::now();
    let mut tree = Tree::empty();
    let mut frame = |dragging, y, instant| {
        let mut diff = diff(dragging);
        tree.diff(diff.as_widget());
        let node = diff.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, size),
        );
        let mut messages = Vec::new();
        diff.as_widget_mut().update(
            &mut tree,
            &Event::Window(window::Event::RedrawRequested(instant)),
            Layout::new(&node),
            mouse::Cursor::Available(Point::new(30.0, y)),
            &renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
            &bounds,
        );
        messages
    };

    assert!(frame(false, 107.0, now).contains(&Message::Scrolled(0.0)));
    assert!(frame(true, 107.0, now).contains(&Message::Entered(5)));
    assert!(frame(true, 107.0, now).is_empty());
    assert!(frame(true, 107.0, now + FRAME_INTERVAL).contains(&Message::Entered(6)));
    assert!(frame(true, -7.0, now + FRAME_INTERVAL * 2).contains(&Message::Entered(0)));
    assert!(frame(true, -7.0, now + FRAME_INTERVAL * 4).contains(&Message::Scrolled(0.0)));
    assert!(frame(false, 107.0, now + FRAME_INTERVAL * 5).is_empty());

    assert!(
        (6..=15)
            .flat_map(|index| frame(true, 107.0, now + FRAME_INTERVAL * index))
            .any(|message| message == Message::Scrolled(140.0))
    );
    assert!(frame(true, 107.0, now + FRAME_INTERVAL * 16).is_empty());
}

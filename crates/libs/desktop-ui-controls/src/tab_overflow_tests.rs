use super::*;
use iced::advanced::{clipboard, renderer::Headless};
use iced::{Color, Event, Font, Pixels, Renderer, Size, mouse, window};
use iced_runtime::UserInterface;

#[tokio::test]
async fn overflow_row_shares_hover_but_keeps_close_and_select_separate() {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let tab = Tab {
        width: 200.0,
        title: "Terminal".into(),
        active: false,
        select: "select",
        close: Some("close"),
        context_menu: Rc::new(|_| "menu"),
        view: Box::new(|| Space::new().into()),
    };
    let size = Size::new(200, 30);
    // The X is opaque against the faint hover background in the rightmost 24 pixels.
    let close_visible = |pixels: &[u8]| {
        pixels
            .chunks_exact(200 * 4)
            .any(|line| line[176 * 4..].chunks_exact(4).any(|pixel| pixel[3] > 128))
    };
    for (x, expected) in [(50.0, "select"), (188.0, "close")] {
        let mut ui = UserInterface::build(
            tab.menu_item(),
            Size::new(200.0, 30.0),
            Default::default(),
            &mut renderer,
        );
        ui.draw(&mut renderer, &Theme::Dark, &Default::default(), mouse::Cursor::Unavailable);
        let pixels = renderer.screenshot(size, 1.0, Color::TRANSPARENT);
        assert!(!close_visible(&pixels));

        let cursor = mouse::Cursor::Available(Point::new(x, 13.0));
        let mut messages = Vec::new();
        ui.update(
            &[Event::Window(window::Event::RedrawRequested(iced::time::Instant::now()))],
            cursor,
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        ui.draw(&mut renderer, &Theme::Dark, &Default::default(), cursor);
        let pixels = renderer.screenshot(size, 1.0, Color::TRANSPARENT);
        assert!(close_visible(&pixels));
        let row = &pixels.as_chunks::<4>().0[13 * 200..14 * 200];
        // Sample the empty area before the label and inside the close button's left padding.
        assert!(row[10][3] > 0);
        assert_eq!(row[10], row[178]);

        ui.update(
            &[
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ],
            cursor,
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        assert_eq!(messages, [expected]);
    }
}

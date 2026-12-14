use super::*;
use std::time::Duration;

#[tokio::test]
async fn closed_backend_channel_finishes_subscription() {
    let (sender, receiver) = mpsc::channel(1);
    drop(sender);
    let data = TerminalSubscriptionData {
        id: 1,
        event_receiver: Arc::new(Mutex::new(receiver)),
    };
    let mut stream = terminal_subscription_stream(&data);
    let event = tokio::time::timeout(Duration::from_secs(1), stream.next())
        .await
        .expect("closed channel must not spin");
    assert!(event.is_none());
}

#[tokio::test]
async fn exit_is_forwarded_and_finishes_subscription_with_sender_alive() {
    let (sender, receiver) = mpsc::channel(1);
    sender.send(AlacrittyEvent::Exit).await.unwrap();
    let data = TerminalSubscriptionData {
        id: 7,
        event_receiver: Arc::new(Mutex::new(receiver)),
    };
    let mut stream = terminal_subscription_stream(&data);
    let event = tokio::time::timeout(Duration::from_secs(1), stream.next())
        .await
        .expect("Exit must be forwarded");
    assert!(matches!(
        event,
        Some(Event::BackendCall(
            7,
            backend::Command::ProcessAlacrittyEvent(AlacrittyEvent::Exit)
        ))
    ));
    assert!(tokio::time::timeout(Duration::from_secs(1), stream.next())
        .await
        .expect("Exit must finish the stream")
        .is_none());
    drop(sender);
}

#[test]
fn adaptive_backgrounds_follow_theme_on_replayed_history_and_live_prompt() {
    use alacritty_terminal::grid::Dimensions;
    use alacritty_terminal::index::Column;
    use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};

    let light = ColorPalette {
        background: "#fafafa".into(),
        foreground: "#181818".into(),
        ..Default::default()
    };
    let mut term = Terminal::attach(
        1,
        Settings {
            theme: ThemeSettings::new(Box::new(light.clone())),
            ..Default::default()
        },
    )
    .with_adaptive_backgrounds();
    term.feed_attached_output(b"\x1b[48;5;255mhistory\x1b[K\x1b[0m\r\n", false, false);
    term.feed_attached_output(&b"\r\n".repeat(25), false, false);
    term.feed_attached_output(
        b"\x1b[48;2;238;238;238mcomposer\x1b[K\x1b[0m",
        false,
        false,
    );

    let check = |term: &mut Terminal, adapts: bool| {
        let foreground = term.theme.get_color(Color::Named(NamedColor::Foreground));
        let background = term.theme.get_color(Color::Named(NamedColor::Background));
        let history = term.backend.renderable_content().history_size;
        assert!(history > 0);
        for (offset, original) in [
            (history, Color::Indexed(255)),
            (0, Color::Spec(Rgb { r: 238, g: 238, b: 238 })),
        ] {
            term.handle(Command::ProxyToBackend(backend::Command::ScrollTo(offset)));
            let grid = &term.backend.renderable_content().grid;
            let line = if offset == 0 { grid.bottommost_line() } else { grid.topmost_line() };
            let row = &grid[line];
            assert_eq!(row[Column(0)].bg, original);
            let remapped = term.theme.adaptive_row_background(row, foreground, background);
            if adapts {
                let (source, fill) = remapped.unwrap();
                assert_eq!(source, original);
                assert_ne!(fill, background);
                assert!(fill.relative_contrast(foreground) >= 4.5);
            } else {
                assert_eq!(remapped, None);
            }
        }
    };
    check(&mut term, false);
    term.handle(Command::ChangeTheme(Box::default()));
    check(&mut term, true);
    term.handle(Command::ChangeTheme(Box::new(light)));
    check(&mut term, false);
    assert!(term.take_attached_input().0.is_empty());
}

#[test]
fn adaptive_backgrounds_recolor_the_dark_composer_on_a_light_theme() {
    use alacritty_terminal::index::Line;
    use alacritty_terminal::vte::ansi::{Color, NamedColor};

    let mut term = Terminal::attach(1, Settings::default());
    term.feed_attached_output(
        b"\x1b[48;5;236m\x1b[K\r\n\
          > \x1b[2mAsk Codex to do anything\x1b[22m\x1b[K\r\n\
          \x1b[K\x1b[0m\r\n\
          \x1b[48;5;235mshort highlight\x1b[0m normal\r\n\
          \x1b[48;2;0;0;100mcolored row\x1b[K\x1b[0m\r\n\
          \x1b[48;5;235;38;5;255mfixed foreground\x1b[K\x1b[0m",
        false,
        false,
    );
    term.handle(Command::ChangeTheme(Box::new(ColorPalette {
        background: "#ecf6fe".into(),
        foreground: "#173b61".into(),
        ..Default::default()
    })));
    let grid = &term.backend.renderable_content().grid;
    let foreground = term.theme.get_color(Color::Named(NamedColor::Foreground));
    let background = term.theme.get_color(Color::Named(NamedColor::Background));
    let remapped = |line| {
        term.theme.adaptive_row_background(&grid[Line(line)], foreground, background)
    };
    let (original, fill) = remapped(0).unwrap();
    assert_eq!(original, Color::Indexed(236));
    assert_ne!(fill, background);
    assert!(fill.relative_contrast(foreground) >= 4.5);
    assert_eq!(remapped(1), Some((original, fill)));
    assert_eq!(remapped(2), Some((original, fill)));
    assert_eq!(remapped(3), None);
    assert_eq!(remapped(4), None);
    assert_eq!(remapped(5), None);
}

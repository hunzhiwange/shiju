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

#[tokio::test]
async fn wakeup_burst_is_coalesced_and_preserves_zero_delay_for_first_and_control_events(
) {
    let (sender, receiver) = mpsc::channel(600);
    let data = TerminalSubscriptionData {
        id: 9,
        event_receiver: Arc::new(Mutex::new(receiver)),
    };
    let mut stream = terminal_subscription_stream(&data);

    for _ in 0..500 {
        sender.try_send(AlacrittyEvent::Wakeup).unwrap();
    }
    sender
        .try_send(AlacrittyEvent::Title("cargo build".into()))
        .unwrap();

    // First Wakeup must arrive immediately without waiting for the coalesce window.
    let first = tokio::time::timeout(Duration::from_millis(5), stream.next())
        .await
        .expect("first Wakeup must not be delayed");
    assert!(matches!(
        first,
        Some(Event::BackendCall(
            9,
            backend::Command::ProcessAlacrittyEvent(AlacrittyEvent::Wakeup)
        ))
    ));

    // Non-Wakeup control events must pass through immediately while Wakeup is coalescing.
    let title = tokio::time::timeout(Duration::from_millis(5), stream.next())
        .await
        .expect("Title must not be delayed by pending Wakeup");
    assert!(matches!(
        title,
        Some(Event::BackendCall(
            9,
            backend::Command::ProcessAlacrittyEvent(AlacrittyEvent::Title(
                ref title
            ))
        )) if title == "cargo build"
    ));

    // All remaining 499 Wakeups within the 12ms window collapse into a single trailing Wakeup.
    let coalesced =
        tokio::time::timeout(Duration::from_millis(100), stream.next())
            .await
            .expect("coalesced Wakeup must fire after window");
    assert!(matches!(
        coalesced,
        Some(Event::BackendCall(
            9,
            backend::Command::ProcessAlacrittyEvent(AlacrittyEvent::Wakeup)
        ))
    ));

    // No extra Wakeups should fire after the coalesced event.
    assert!(
        tokio::time::timeout(Duration::from_millis(30), stream.next())
            .await
            .is_err(),
        "500 burst Wakeups must collapse to 2 events total"
    );

    // After idle >= coalesce window, interactive key echo Wakeup arrives immediately.
    sender.send(AlacrittyEvent::Wakeup).await.unwrap();
    let echo = tokio::time::timeout(Duration::from_millis(5), stream.next())
        .await
        .expect("post-idle Wakeup must deliver immediately");
    assert!(matches!(
        echo,
        Some(Event::BackendCall(
            9,
            backend::Command::ProcessAlacrittyEvent(AlacrittyEvent::Wakeup)
        ))
    ));

    // Exit arriving during a pending Wakeup still forwards immediately and finishes the stream.
    sender.send(AlacrittyEvent::Wakeup).await.unwrap();
    sender.send(AlacrittyEvent::Exit).await.unwrap();
    let exit = tokio::time::timeout(Duration::from_millis(5), stream.next())
        .await
        .expect("Exit must not wait for pending Wakeup");
    assert!(matches!(
        exit,
        Some(Event::BackendCall(
            9,
            backend::Command::ProcessAlacrittyEvent(AlacrittyEvent::Exit)
        ))
    ));
    assert!(
        tokio::time::timeout(Duration::from_millis(50), stream.next())
            .await
            .expect("Exit must terminate stream")
            .is_none()
    );
    drop(sender);
}

#[tokio::test]
async fn pending_wakeup_is_flushed_before_eof_when_sender_drops() {
    let (sender, receiver) = mpsc::channel(600);
    for _ in 0..500 {
        sender.try_send(AlacrittyEvent::Wakeup).unwrap();
    }
    drop(sender);

    let data = TerminalSubscriptionData {
        id: 11,
        event_receiver: Arc::new(Mutex::new(receiver)),
    };
    let events: Vec<_> = tokio::time::timeout(
        Duration::from_secs(1),
        terminal_subscription_stream(&data).collect(),
    )
    .await
    .expect("stream must finish after sender drops");

    assert_eq!(events.len(), 2);
    for event in events {
        assert!(matches!(
            event,
            Event::BackendCall(
                11,
                backend::Command::ProcessAlacrittyEvent(AlacrittyEvent::Wakeup)
            )
        ));
    }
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
    term.feed_attached_output(
        b"\x1b[48;5;255mhistory\x1b[K\x1b[0m\r\n",
        false,
        false,
    );
    term.feed_attached_output(&b"\r\n".repeat(25), false, false);
    term.feed_attached_output(
        b"\x1b[48;2;238;238;238mcomposer\x1b[K\x1b[0m",
        false,
        false,
    );

    let check = |term: &mut Terminal, adapts: bool| {
        let foreground =
            term.theme.get_color(Color::Named(NamedColor::Foreground));
        let background =
            term.theme.get_color(Color::Named(NamedColor::Background));
        let history = term.backend.renderable_content().history_size;
        assert!(history > 0);
        for (offset, original) in [
            (history, Color::Indexed(255)),
            (
                0,
                Color::Spec(Rgb {
                    r: 238,
                    g: 238,
                    b: 238,
                }),
            ),
        ] {
            term.handle(Command::ProxyToBackend(backend::Command::ScrollTo(
                offset,
            )));
            let grid = &term.backend.renderable_content().grid;
            let line = if offset == 0 {
                grid.bottommost_line()
            } else {
                grid.topmost_line()
            };
            let row = &grid[line];
            assert_eq!(row[Column(0)].bg, original);
            let remapped = term
                .theme
                .adaptive_row_background(row, foreground, background);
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
        term.theme.adaptive_row_background(
            &grid[Line(line)],
            foreground,
            background,
        )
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

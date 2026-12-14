use super::*;
use crate::settings::Settings;
use crate::terminal::Command::ProxyToBackend;
use iced::advanced::renderer::Headless;

#[test]
fn combining_marks_and_emoji_survive_separate_pty_reads() {
    let mut term = Terminal::attach(1, Settings::default());
    for part in [
        "e", "\u{301}", "中", "👩", "\u{200d}", "💻", "👍🏽", "🇨🇳", "❤️", "!",
    ] {
        term.feed_attached_output(part.as_bytes(), false, false);
    }
    let content = term.backend.renderable_content();
    let glyphs = row_glyphs(&content.grid[Line(0)][..]);
    let text: Vec<_> = glyphs.iter().map(|g| g.2.as_str()).collect();
    assert_eq!(text, ["e\u{301}", "中", "👩‍💻", "👍🏽", "🇨🇳", "❤️", "!"]);
    assert_eq!((glyphs[1].0, glyphs[1].1), (1, 2));
    assert_eq!(glyphs[2].0, 3);
    assert_eq!(glyphs.last().unwrap().0 + 1, content.cursor_point.column.0);
}

#[test]
fn scrolled_snapshot_keeps_only_the_visible_rows() {
    let mut term = Terminal::attach(1, Settings::default());
    term.feed_attached_output(b"first", false, false);
    term.feed_attached_output(&b"\r\n".repeat(100), false, false);
    term.feed_attached_output(b"last", false, false);
    let history = term.backend.renderable_content().history_size;
    assert!(history > 0);
    term.handle(ProxyToBackend(Command::ScrollTo(history)));
    let content = term.backend.renderable_content();
    assert_eq!(content.grid.history_size(), 0);
    assert_eq!(content.grid[Line(0)][Column(0)].c, 'f');
    term.handle(ProxyToBackend(Command::ScrollTo(0)));
    let grid = &term.backend.renderable_content().grid;
    assert_eq!(grid[grid.bottommost_line()][Column(0)].c, 'l');
}

#[tokio::test]
async fn cached_geometry_rebuilds_only_changed_rows() {
    let renderer = <iced::Renderer as Headless>::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
        Some("tiny-skia"),
    )
    .await
    .expect("tiny-skia renderer");
    let mut term = Terminal::attach(1, Settings::default());
    let state = TerminalViewState::new(term.widget_id().clone());
    let draw = |term: &Terminal| {
        let view = TerminalView { term };
        let content = term.backend.renderable_content();
        let mut rebuilt = Vec::new();
        for (index, cache) in content.rows.iter().enumerate() {
            let _ = cache.draw(&renderer, Size::new(800.0, 600.0), |frame| {
                rebuilt.push(index);
                view.draw_row(frame, content, &state, index);
            });
        }
        rebuilt
    };
    assert_eq!(
        draw(&term).len(),
        term.backend.renderable_content().rows.len()
    );
    term.feed_attached_output(b"e", false, false);
    assert_eq!(draw(&term), [0]);
    term.feed_attached_output("\u{301}".as_bytes(), false, false);
    assert_eq!(draw(&term), [0]);
    term.feed_attached_output("\r\n👩‍💻".as_bytes(), false, false);
    assert_eq!(draw(&term), [0, 1]);
    term.backend.sync();
    assert!(draw(&term).is_empty());
    term.handle(ProxyToBackend(Command::SelectAll));
    assert!(draw(&term).contains(&0));
}

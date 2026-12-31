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

#[test]
fn pure_ascii_row_merges_into_single_run_and_skips_empty_rows() {
    let mut term = Terminal::attach(1, Settings::default());
    let cell_width = term.backend.renderable_content().terminal_size.cell_width;
    let cell_height =
        f32::from(term.backend.renderable_content().terminal_size.cell_height);
    assert!(
        term.font.can_batch_ascii(false, false, cell_width),
        "default monospace font must support ASCII run batching"
    );

    term.handle(ProxyToBackend(Command::Resize(
        Some(Size::new(160.0 * cell_width, 10.0 * cell_height)),
        None,
    )));
    let full_line: String = (0..160)
        .map(|idx| (b'a' + (idx % 26) as u8) as char)
        .collect();
    term.feed_attached_output(
        format!(
            "  cargo build --release --package shiju  \r\n{full_line}\r\n\r\n"
        )
        .as_bytes(),
        false,
        false,
    );

    let view = TerminalView { term: &term };
    let content = term.backend.renderable_content();
    let state = TerminalViewState::new(term.widget_id().clone());

    let row0 = view.row_segments(content, &state, 0);
    assert_eq!(row0.len(), 1);
    match &row0[0] {
        RowSegment::AsciiRun {
            start_col,
            cols,
            text,
            ..
        } => {
            assert_eq!(*start_col, 2);
            assert_eq!(*cols, 37);
            assert_eq!(text, "cargo build --release --package shiju");
        },
        other => panic!("expected single AsciiRun, got {other:?}"),
    }

    let row1 = view.row_segments(content, &state, 1);
    assert_eq!(row1.len(), 1);
    match &row1[0] {
        RowSegment::AsciiRun {
            start_col,
            cols,
            text,
            ..
        } => {
            assert_eq!(*start_col, 0);
            assert_eq!(*cols, 160);
            assert_eq!(text, &full_line);
        },
        other => panic!("expected full-width AsciiRun, got {other:?}"),
    }

    assert!(view.row_segments(content, &state, 2).is_empty());
}

#[test]
fn mixed_cjk_combining_emoji_and_box_drawing_split_runs_with_exact_offsets() {
    let mut term = Terminal::attach(1, Settings::default());
    term.feed_attached_output(
        "hi 中文 e\u{301} 👩‍💻 ─ end\r\n".as_bytes(),
        false,
        false,
    );

    let view = TerminalView { term: &term };
    let content = term.backend.renderable_content();
    let state = TerminalViewState::new(term.widget_id().clone());
    let segments = view.row_segments(content, &state, 0);

    let summary: Vec<(&str, usize, usize, &str)> = segments
        .iter()
        .map(|seg| match seg {
            RowSegment::AsciiRun {
                start_col,
                cols,
                text,
                ..
            } => {
                assert!(
                    text.bytes().all(|b| b.is_ascii_graphic() || b == b' '),
                    "AsciiRun must contain only printable ASCII: {text:?}"
                );
                ("ascii", *start_col, *cols, text.as_str())
            },
            RowSegment::Glyph {
                col, width, text, ..
            } => ("glyph", *col, *width, text.as_str()),
        })
        .collect();

    assert_eq!(summary[0], ("ascii", 0, 2, "hi"));
    assert_eq!(summary[1], ("glyph", 3, 2, "中"));
    assert_eq!(summary[2], ("glyph", 5, 2, "文"));
    assert_eq!(summary[3], ("glyph", 8, 1, "e\u{301}"));
    assert_eq!(summary[4].0, "glyph");
    assert_eq!(summary[4].1, 10);
    assert_eq!(summary[4].3, "👩‍💻");
    let after_emoji = summary[4].1 + summary[4].2 + 1;
    assert_eq!(summary[5], ("glyph", after_emoji, 1, "─"));
    assert_eq!(summary[6], ("ascii", after_emoji + 2, 3, "end"));
    assert_eq!(summary.len(), 7);
}

#[test]
fn style_cursor_and_hyperlink_boundaries_split_ascii_runs_accurately() {
    let mut term = Terminal::attach(1, Settings::default());
    term.feed_attached_output(
        concat!(
            "\x1b[31mred\x1b[32m green \x1b[1mbold\x1b[0m \x1b[4munder\x1b[0m \x1b[9mstrike\x1b[0m\r\n",
            "go \x1b]8;;https://example.com\x07link\x1b]8;;\x07 now\r\n",
            "open https://example.com ok\r\n",
            "abcdef\x1b[4;4H",
        )
        .as_bytes(),
        false,
        false,
    );

    let mut state = TerminalViewState::new(term.widget_id().clone());
    // Hover the URL on row 2 ("https://example.com" spans cols 5..=23).
    state.mouse_position_on_grid = TerminalGridPoint::new(Line(2), Column(7));
    term.handle(ProxyToBackend(Command::ProcessLink(
        LinkAction::Hover,
        state.mouse_position_on_grid,
    )));

    let view = TerminalView { term: &term };
    let content = term.backend.renderable_content();

    // Row 0: color / bold / underline / strikeout boundaries
    let row0 = view.row_segments(content, &state, 0);
    let row0_runs: Vec<_> = row0
        .iter()
        .map(|seg| match seg {
            RowSegment::AsciiRun {
                start_col,
                cols,
                text,
                style,
            } => (
                *start_col,
                *cols,
                text.as_str(),
                style.bold,
                style.underline,
                style.strikeout,
            ),
            other => panic!("expected AsciiRun on row 0, got {other:?}"),
        })
        .collect();
    assert_eq!(
        row0_runs,
        [
            (0, 3, "red", false, false, false),
            (4, 5, "green", false, false, false),
            (10, 4, "bold", true, false, false),
            (15, 5, "under", false, true, false),
            (21, 6, "strike", false, false, true),
        ]
    );

    // Row 1: OSC 8 hyperlink boundaries
    let row1 = view.row_segments(content, &state, 1);
    let row1_runs: Vec<_> = row1
        .iter()
        .map(|seg| match seg {
            RowSegment::AsciiRun {
                start_col,
                cols,
                text,
                style,
            } => (*start_col, *cols, text.as_str(), style.hyperlink),
            other => panic!("expected AsciiRun on row 1, got {other:?}"),
        })
        .collect();
    assert_eq!(
        row1_runs,
        [
            (0, 2, "go", false),
            (3, 4, "link", true),
            (8, 3, "now", false),
        ]
    );

    // Row 2: hovered URL hyperlink underline boundaries
    let row2 = view.row_segments(content, &state, 2);
    let row2_runs: Vec<_> = row2
        .iter()
        .map(|seg| match seg {
            RowSegment::AsciiRun {
                start_col,
                cols,
                text,
                style,
            } => (
                *start_col,
                *cols,
                text.as_str(),
                style.underline,
                style.hyperlink,
            ),
            other => panic!("expected AsciiRun on row 2, got {other:?}"),
        })
        .collect();
    assert_eq!(
        row2_runs,
        [
            (0, 4, "open", false, false),
            (5, 19, "https://example.com", true, true),
            (25, 2, "ok", false, false),
        ]
    );

    // Row 3: block cursor at col 3 ('d') splits run and uses contrasting bg color
    let default_bg = term
        .theme
        .get_color(ansi::Color::Named(NamedColor::Background));
    let row3 = view.row_segments(content, &state, 3);
    assert_eq!(row3.len(), 3);
    assert!(matches!(
        &row3[0],
        RowSegment::AsciiRun { start_col: 0, cols: 3, text, .. } if text == "abc"
    ));
    assert!(matches!(
        &row3[1],
        RowSegment::Glyph {
            col: 3,
            width: 1,
            text,
            style,
            is_cursor: true,
        } if text == "d" && style.fg == default_bg
    ));
    assert!(matches!(
        &row3[2],
        RowSegment::AsciiRun { start_col: 4, cols: 2, text, .. } if text == "ef"
    ));
}

#[tokio::test]
async fn batched_ascii_run_keeps_column_alignment_at_fractional_font_sizes() {
    use iced::advanced::Layout;

    let mut renderer = <iced::Renderer as Headless>::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
        Some("tiny-skia"),
    )
    .await
    .expect("tiny-skia renderer");

    for font_size in [12.0_f32, 13.0, 14.0, 15.0, 16.0] {
        let mut settings = Settings::default();
        settings.font.size = font_size;
        let mut palette = crate::ColorPalette::default();
        palette.background = "#000000".into();
        palette.foreground = "#ffffff".into();
        palette.red = "#ff0000".into();
        settings.theme = crate::settings::ThemeSettings::new(Box::new(palette));

        let mut term = Terminal::attach(1, settings);
        let size = term.backend.renderable_content().terminal_size;
        let cell_width = size.cell_width;
        let cell_height = f32::from(size.cell_height);
        assert!(
            term.font.can_batch_ascii(false, false, cell_width),
            "monospace font at {font_size}px should batch"
        );

        let bounds = Size::new(500.0, 120.0);
        term.handle(ProxyToBackend(Command::Resize(Some(bounds), None)));
        // 30 ASCII chars followed by an empty red background marker at col 30..32
        // and spaces after col 32: any horizontal drift would paint white ink
        // inside the red marker cells or past col 30.
        term.feed_attached_output(
            format!("{}\x1b[41m  \x1b[0m\r\n", "M".repeat(30)).as_bytes(),
            false,
            false,
        );

        let mut element = TerminalView::show(&term);
        let viewport = Rectangle::with_size(bounds);
        iced::advanced::Renderer::reset(&mut renderer, viewport);
        let mut tree = Tree::new(element.as_widget());
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &iced_core::layout::Limits::new(Size::ZERO, bounds),
        );
        element.as_widget().draw(
            &tree,
            &mut renderer,
            &Theme::Dark,
            &iced::advanced::renderer::Style::default(),
            Layout::new(&node),
            Cursor::Unavailable,
            &viewport,
        );
        let pixels =
            renderer.screenshot(Size::new(500, 120), 1.0, Color::TRANSPARENT);
        let pixel = |x: usize, y: usize| {
            &pixels[(y * 500 + x) * 4..(y * 500 + x) * 4 + 4]
        };
        let row_h = cell_height as usize;

        // Column 29 (last 'M') must contain bright ink.
        let col29_start = (29.0 * cell_width).ceil() as usize;
        let col29_end = (30.0 * cell_width).floor() as usize;
        assert!(
            (0..row_h).any(|y| (col29_start..col29_end)
                .any(|x| pixel(x, y) != [0, 0, 0, 255])),
            "font_size={font_size}: column 29 must contain ink"
        );

        // Column 30..32 interior must remain pure red background (zero drift from 'M' run).
        let col30_inner = (30.0 * cell_width).ceil() as usize + 1;
        let col32_inner = (32.0 * cell_width).floor() as usize - 1;
        assert!(
            (1..row_h - 1).all(|y| (col30_inner..col32_inner)
                .all(|x| pixel(x, y) == [255, 0, 0, 255])),
            "font_size={font_size}: ASCII run drifted into column 30..32 red marker (cell_width={cell_width})"
        );
    }
}

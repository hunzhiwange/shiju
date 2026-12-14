use ratatui::style::Color;
use unicode_width::UnicodeWidthChar;

pub(crate) fn cursor_position(input: &str, cursor_idx: usize) -> (u16, u16) {
    let mut row: u16 = 0;
    let mut col: u16 = 0;

    for ch in input.chars().take(cursor_idx) {
        if ch == '\n' {
            row = row.saturating_add(1);
            col = 0;
        } else {
            let width = u16::try_from(ch.width().unwrap_or(0)).unwrap_or(u16::MAX);
            col = col.saturating_add(width);
        }
    }

    (row, col)
}

pub(crate) fn neon_breath_color(phase: usize) -> Color {
    const PALETTE: [Color; 8] = [
        Color::Rgb(0, 170, 220),
        Color::Rgb(0, 200, 240),
        Color::Rgb(20, 230, 255),
        Color::Rgb(60, 255, 245),
        Color::Rgb(20, 230, 255),
        Color::Rgb(0, 200, 240),
        Color::Rgb(0, 170, 220),
        Color::Rgb(0, 145, 205),
    ];

    PALETTE[phase % PALETTE.len()]
}

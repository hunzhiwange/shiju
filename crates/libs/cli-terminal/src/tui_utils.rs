//! 终端光标坐标与呼吸动画颜色。

use ratatui::style::Color;
use unicode_width::UnicodeWidthChar;

/// 将字符索引转换为从零开始的 `(行, 显示列)`。
/// 换行重置列号，其他字符按 Unicode 显示宽度累加；坐标使用饱和运算。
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

/// 按阶段索引循环取八色呼吸调色板。
pub(crate) fn neon_breath_color(phase: usize) -> Color {
    const PALETTE: [Color; 8] = [
        Color::Rgb(0, 170, 220),  // 深蓝色
        Color::Rgb(0, 200, 240),  // 亮蓝色
        Color::Rgb(20, 230, 255), // 浅蓝色
        Color::Rgb(60, 255, 245), // 青色（峰值）
        Color::Rgb(20, 230, 255), // 浅蓝色
        Color::Rgb(0, 200, 240),  // 亮蓝色
        Color::Rgb(0, 170, 220),  // 深蓝色
        Color::Rgb(0, 145, 205),  // 暗蓝色（谷值）
    ];

    PALETTE[phase % PALETTE.len()]
}

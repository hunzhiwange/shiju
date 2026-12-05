//! 终端中的识矩品牌标识。

use super::theme::{ACCENT_CYAN, ACCENT_RED, TEXT_MUTED};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

/// 返回中文名与英文名两行标识，分别使用强调色和弱化色。
pub(crate) fn logo_text_lines(_scale: usize) -> Vec<Line<'static>> {
    let red_bold = Style::default().fg(ACCENT_RED).add_modifier(Modifier::BOLD);
    let cyan_bold = Style::default().fg(ACCENT_CYAN).add_modifier(Modifier::BOLD);
    let en_style = Style::default().fg(TEXT_MUTED);

    vec![
        Line::from(vec![Span::styled("识", red_bold), Span::styled("矩", cyan_bold)]),
        Line::from(vec![Span::styled("ShiJu", en_style)]),
    ]
}

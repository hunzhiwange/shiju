use tui_input::key_hint;
use tui_render::renderable::Renderable;
use tui_contracts::action::V3FooterData;
use crossterm::event::KeyCode;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};
use unicode_width::UnicodeWidthStr;

const INDENT: &str = "  ";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FooterMode {
    #[default]
    ComposerEmpty,
    ComposerHasDraft,
    Working,
    ShortcutOverlay,
    HistorySearch,
}

#[derive(Clone, Debug, Default)]
pub struct FooterProps {
    pub mode: FooterMode,
    pub data: V3FooterData,
    pub queued_count: usize,
    pub attachment_count: usize,
}

fn compact_tokens(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        format!("{:.1}M", tokens as f64 / 1_000_000.0)
    } else if tokens >= 1_000 {
        format!("{:.1}k", tokens as f64 / 1_000.0)
    } else {
        tokens.to_string()
    }
}

fn context_spans(
    data: &V3FooterData,
    queued_count: usize,
    attachment_count: usize,
) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    if let Some(model) = &data.model {
        spans.push(Span::from(model.clone()).dim());
    }
    if let Some(permission) = &data.permission {
        if !spans.is_empty() {
            spans.push(" · ".dim());
        }
        spans.push(Span::from(permission.clone()).dim());
    }
    if let Some(directory) = &data.directory {
        if !spans.is_empty() {
            spans.push(" · ".dim());
        }
        spans.push(Span::from(directory.clone()).dim());
    }
    if let Some(percent) = data.context_window_percent {
        if !spans.is_empty() {
            spans.push(" · ".dim());
        }
        let usage = data
            .context_window_used_tokens
            .map(compact_tokens)
            .map_or_else(|| format!("{percent}% ctx"), |tokens| format!("{percent}% ctx/{tokens}"));
        spans.push(Span::from(usage).dim());
    }
    if queued_count > 0 {
        if !spans.is_empty() {
            spans.push(" · ".dim());
        }
        spans.push(Span::from(format!("{queued_count} queued")).dim());
    }
    if attachment_count > 0 {
        if !spans.is_empty() {
            spans.push(" · ".dim());
        }
        spans.push(Span::from(format!("{attachment_count} attached")).dim());
    }
    spans
}

fn left_line(props: &FooterProps) -> Line<'static> {
    match props.mode {
        FooterMode::HistorySearch => Line::from("Ctrl+R older · Enter accept · Esc restore"),
        FooterMode::ComposerEmpty => {
            Line::from(vec![key_hint::plain(KeyCode::Char('?')).into(), " shortcuts".into()])
        }
        FooterMode::ComposerHasDraft => {
            if props.data.is_task_running {
                Line::from(vec![key_hint::plain(KeyCode::Tab).into(), " queue".into()])
            } else {
                Line::from("Enter send · Shift+Enter newline")
            }
        }
        FooterMode::Working => {
            Line::from(vec![key_hint::plain(KeyCode::Esc).into(), " interrupt".into()])
        }
        FooterMode::ShortcutOverlay => Line::from(
            "Enter send · Tab queue · Esc cancel · ↑/↓ history · Ctrl+G editor · Ctrl+T transcript",
        ),
    }
}

fn fallback_line(props: &FooterProps, width: u16) -> Line<'static> {
    let left = left_line(props);
    let context = context_spans(&props.data, props.queued_count, props.attachment_count);
    let left_width = left.width();
    let context_width: usize =
        context.iter().map(|span| UnicodeWidthStr::width(span.content.as_ref())).sum();
    let available = usize::from(width.saturating_sub(INDENT.len() as u16));
    if left_width + context_width < available.saturating_sub(1) && !context.is_empty() {
        let mut spans = left.spans;
        spans.push("  ".into());
        spans.extend(context);
        return Line::from(spans);
    }
    if left_width <= available {
        return left;
    }
    if props.mode == FooterMode::HistorySearch {
        return Line::from("Esc restore");
    }
    if props.data.is_task_running {
        return Line::from("Esc interrupt");
    }
    Line::from("Enter send")
}

pub fn footer_height(props: &FooterProps, width: u16) -> u16 {
    if width < 12 {
        0
    } else if matches!(props.mode, FooterMode::ShortcutOverlay | FooterMode::HistorySearch) {
        2
    } else {
        1
    }
}

pub fn render_footer(props: &FooterProps, area: Rect, buf: &mut Buffer) {
    if area.is_empty() || footer_height(props, area.width) == 0 {
        return;
    }
    let line = fallback_line(props, area.width);
    let line_area = Rect::new(area.x, area.y, area.width, 1);
    Paragraph::new(Line::from({
        let mut spans = vec![Span::from(INDENT)];
        spans.extend(line.spans);
        spans
    }))
    .render(line_area, buf);
    if matches!(props.mode, FooterMode::ShortcutOverlay) && area.height > 1 {
        Paragraph::new(Line::from(vec![
            Span::from("  "),
            Span::from("Ctrl+C interrupt · Ctrl+R history search · Ctrl+Y yank").dim(),
        ]))
        .render(Rect::new(area.x, area.y + 1, area.width, 1), buf);
    }
}

#[cfg(test)]
fn footer_line(props: &FooterProps, width: u16) -> Line<'static> {
    fallback_line(props, width)
}

impl Renderable for FooterProps {
    fn render(&self, area: Rect, buf: &mut Buffer) {
        render_footer(self, area, buf);
    }

    fn desired_height(&self, width: u16) -> u16 {
        footer_height(self, width)
    }
}

#[cfg(test)]
#[path = "footer_tests.rs"]
mod tests;

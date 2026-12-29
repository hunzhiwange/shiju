use ratatui::prelude::*;

use tui_render::line_utils::prefix_lines;
use tui_contracts::event::V3DisplayEvent;

mod exec;
mod messages;
mod patches;
pub(crate) mod session;

pub use exec::ExecHistoryCell;
pub use messages::{AgentMessageCell, PlainHistoryCell, UserHistoryCell};
pub(crate) use patches::PatchHistoryCell;
pub use session::SessionHistoryCell;

pub use tui_render::history_cell::HistoryCell;

pub fn history_cell_for(event: &V3DisplayEvent) -> Box<dyn HistoryCell> {
    match event {
        V3DisplayEvent::Collaboration { rows } => Box::new(CollaborationCell(rows.clone())),
        V3DisplayEvent::User { text, attachments } => {
            Box::new(UserHistoryCell::new(text.clone(), attachments.clone()))
        }
        V3DisplayEvent::Assistant { markdown } => Box::new(AgentMessageCell::new(markdown.clone())),
        V3DisplayEvent::ToolCall { call_id, tool, command } => {
            Box::new(ExecHistoryCell::from_pending(call_id.clone(), tool.clone(), command.clone()))
        }
        V3DisplayEvent::ToolResult { call_id, tool, command, output, exit_code, duration_ms } => {
            Box::new(ExecHistoryCell::from_result(
                call_id.clone(),
                tool.clone(),
                command.clone(),
                output.clone(),
                *exit_code,
                *duration_ms,
            ))
        }
        V3DisplayEvent::FileDiff { diff } => Box::new(PatchHistoryCell::new(diff.clone())),
        V3DisplayEvent::Thinking { text } => Box::new(PlainHistoryCell::bullet("thinking", text)),
        V3DisplayEvent::Step { title, status } => Box::new(PlainHistoryCell::bullet(
            "step",
            &super::step::format_step(title, *status),
        )),
        V3DisplayEvent::System { text } => Box::new(PlainHistoryCell::label("system", text)),
        V3DisplayEvent::Error { message } => Box::new(PlainHistoryCell::label("error", message)),
        V3DisplayEvent::Attachment { attachment } => {
            Box::new(PlainHistoryCell::attachment(&attachment.label, attachment.path.as_deref()))
        }
        V3DisplayEvent::Progress { label, detail } => {
            Box::new(PlainHistoryCell::progress(label, detail.as_deref()))
        }
        V3DisplayEvent::CompactBoundary { summary } => {
            Box::new(SessionHistoryCell::compact_boundary(summary))
        }
        V3DisplayEvent::Unknown { type_name, detail } => {
            Box::new(PlainHistoryCell::label(type_name, detail))
        }
    }
}

#[derive(Debug)]
struct CollaborationCell(Vec<String>);

impl HistoryCell for CollaborationCell {
    fn display_lines(&self, width: u16) -> Vec<Line<'static>> {
        use unicode_segmentation::UnicodeSegmentation;
        let mut lines = Vec::new();
        for row in &self.0 {
            let mut line = String::new();
            let mut used = 0;
            for cluster in row.graphemes(true) {
                if cluster.chars().any(char::is_control) {
                    continue;
                }
                let columns = Span::raw(cluster).width();
                if used > 0 && used + columns > usize::from(width.max(1)) {
                    lines.push(Line::from(std::mem::take(&mut line)));
                    used = 0;
                }
                line.push_str(cluster);
                used += columns;
            }
            lines.push(Line::from(line));
        }
        lines
    }
}

pub fn render_display_event(event: &V3DisplayEvent, width: u16) -> Vec<Line<'static>> {
    history_cell_for(event).display_lines(width)
}

pub(crate) fn prefixed_lines(
    lines: Vec<Line<'static>>,
    first: &'static str,
    rest: &'static str,
) -> Vec<Line<'static>> {
    prefix_lines(lines, first.into(), rest.into())
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

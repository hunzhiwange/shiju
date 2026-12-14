use ratatui::prelude::*;

use crate::V3SessionDisplayData;
use tui_text::line_truncation::truncate_line_with_ellipsis_if_overflow;
use tui_text::width::display_width;

use super::HistoryCell;

pub(crate) const SESSION_HEADER_MAX_INNER_WIDTH: usize = 56;

use tui_render::card::{card_inner_width, with_border_with_inner_width};

#[derive(Debug)]
enum SessionHistoryKind {
    CompactBoundary(String),
    Header(V3SessionDisplayData),
}

#[derive(Debug)]
pub struct SessionHistoryCell {
    kind: SessionHistoryKind,
}

impl SessionHistoryCell {
    #[must_use]
    pub fn compact_boundary(summary: &str) -> Self {
        Self { kind: SessionHistoryKind::CompactBoundary(summary.to_string()) }
    }

    #[must_use]
    pub fn header(data: V3SessionDisplayData) -> Self {
        Self { kind: SessionHistoryKind::Header(data) }
    }

    fn header_lines(data: &V3SessionDisplayData, width: u16) -> Vec<Line<'static>> {
        let Some(inner_width) = card_inner_width(width, SESSION_HEADER_MAX_INNER_WIDTH) else {
            return Vec::new();
        };
        const MODEL_LABEL: &str = "model:";
        const DIRECTORY_LABEL: &str = "directory:";
        const GATEWAY_LABEL: &str = "gateway:";
        const PERMISSIONS_LABEL: &str = "permissions:";
        const SESSION_LABEL: &str = "session:";
        let label_width =
            [MODEL_LABEL, DIRECTORY_LABEL, GATEWAY_LABEL, PERMISSIONS_LABEL, SESSION_LABEL]
                .into_iter()
                .map(str::len)
                .max()
                .unwrap_or_default();
        let row = |label: &str, value: String| {
            Line::from(vec![format!("{label:<label_width$} ").dim(), Span::from(value)])
        };
        let directory_prefix_width =
            display_width(DIRECTORY_LABEL) + 1 + label_width - DIRECTORY_LABEL.len();
        let directory_width = inner_width.saturating_sub(directory_prefix_width);
        let directory = tui_text::text_formatting::center_truncate_path(
            data.cwd.display().to_string().as_str(),
            directory_width,
        );
        let session = data
            .session_title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
            .or(data.session_id.as_deref())
            .unwrap_or("<new session>");
        let lines = vec![
            Line::from(vec![
                ">_ ".dim(),
                "ShiJu".bold(),
                " ".dim(),
                format!("(v{})", data.version).dim(),
            ]),
            Line::default(),
            row(MODEL_LABEL, data.model.clone()),
            row(DIRECTORY_LABEL, directory),
            row(GATEWAY_LABEL, data.gateway_endpoint.clone()),
            row(PERMISSIONS_LABEL, data.permissions.clone()),
            row(SESSION_LABEL, session.to_string()),
        ];
        let lines = lines
            .into_iter()
            .map(|line| truncate_line_with_ellipsis_if_overflow(line, inner_width))
            .collect();
        with_border_with_inner_width(lines, inner_width)
    }
}

impl HistoryCell for SessionHistoryCell {
    fn display_lines(&self, width: u16) -> Vec<Line<'static>> {
        match &self.kind {
            SessionHistoryKind::Header(data) => Self::header_lines(data, width),
            SessionHistoryKind::CompactBoundary(summary) => {
                let width = usize::from(width).max(1);
                let text = format!("── compacted history: {summary} ──");
                let text = if text.chars().count() > width {
                    text.chars().take(width).collect::<String>()
                } else {
                    text
                };
                vec![Line::from(text).dim()]
            }
        }
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;

use ratatui::prelude::*;
use ratatui::style::Stylize;

use tui_render::history_cell::HistoryCell;
use tui_render::card::card_inner_width;
use tui_render::card::with_border_with_inner_width;
use tui_text::line_truncation::truncate_line_with_ellipsis_if_overflow;

use super::V3SessionDisplayData;
use super::format::FieldFormatter;
use super::format::format_tokens_compact;

const STATUS_MAX_INNER_WIDTH: usize = 76;

#[derive(Clone, Debug)]
pub struct StatusHistoryCell {
    data: V3SessionDisplayData,
}

impl StatusHistoryCell {
    #[must_use]
    pub fn new(data: V3SessionDisplayData) -> Self {
        Self { data }
    }

    fn content_lines(&self, inner_width: usize) -> Vec<Line<'static>> {
        let labels = ["Model", "Directory", "Gateway", "Permissions", "Session", "Token usage"];
        let formatter = FieldFormatter::from_labels(labels);
        let session = self
            .data
            .session_title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
            .or(self.data.session_id.as_deref())
            .unwrap_or("<new session>");
        let usage = &self.data.token_usage;
        let usage_summary = format!(
            "{} total  ({} input + {} output)",
            format_tokens_compact(usage.total()),
            format_tokens_compact(usage.input),
            format_tokens_compact(usage.output),
        );

        let mut lines = vec![
            Line::from(vec![
                " >_ ".dim(),
                "ShiJu".bold(),
                " ".dim(),
                format!("(v{})", self.data.version).dim(),
            ]),
            Line::default(),
            formatter.line("Model", vec![self.data.model.clone().into()]),
            formatter.line("Directory", vec![self.data.cwd.display().to_string().into()]),
            formatter.line("Gateway", vec![self.data.gateway_endpoint.clone().into()]),
            formatter.line("Permissions", vec![self.data.permissions.clone().into()]),
            formatter.line("Session", vec![session.to_string().into()]),
            Line::default(),
            formatter.line("Token usage", vec![usage_summary.into()]),
        ];
        if usage.cached > 0 || usage.reasoning > 0 {
            lines.push(formatter.continuation(vec![
                format!(
                    "{} cached + {} reasoning",
                    format_tokens_compact(usage.cached),
                    format_tokens_compact(usage.reasoning),
                )
                .dim(),
            ]));
        }
        lines
            .into_iter()
            .map(|line| truncate_line_with_ellipsis_if_overflow(line, inner_width))
            .collect()
    }
}

impl HistoryCell for StatusHistoryCell {
    fn display_lines(&self, width: u16) -> Vec<Line<'static>> {
        let Some(inner_width) = card_inner_width(width, STATUS_MAX_INNER_WIDTH) else {
            return Vec::new();
        };
        with_border_with_inner_width(self.content_lines(inner_width), inner_width)
    }
}

#[cfg(test)]
#[path = "card_tests.rs"]
mod tests;

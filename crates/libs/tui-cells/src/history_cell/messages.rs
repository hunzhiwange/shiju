use super::{HistoryCell, prefixed_lines};
use ratatui::prelude::*;
use std::sync::{Arc, Mutex};
use tui_contracts::event::V3Attachment;
use tui_text::wrapping::{RtOptions, adaptive_wrap_line};
use tui_theme::style::{proposed_plan_style, user_message_style};

#[derive(Debug)]
pub struct UserHistoryCell {
    text: String,
    attachments: Vec<V3Attachment>,
}

impl UserHistoryCell {
    pub fn new(text: String, attachments: Vec<V3Attachment>) -> Self {
        Self { text, attachments }
    }
}

impl HistoryCell for UserHistoryCell {
    fn display_lines(&self, width: u16) -> Vec<Line<'static>> {
        let content_width = usize::from(width).saturating_sub(2).max(1);
        let mut lines = Vec::new();
        for source in self.text.lines().chain(self.text.is_empty().then_some("")) {
            let line = Line::from(source.to_string());
            lines.extend(
                adaptive_wrap_line(&line, RtOptions::new(content_width))
                    .into_iter()
                    .map(|line| tui_render::line_utils::line_to_static(&line)),
            );
        }
        for attachment in &self.attachments {
            let path =
                attachment.path.as_deref().map(|path| format!(" ({path})")).unwrap_or_default();
            lines.push(Line::from(format!("{}{}", attachment.label, path)));
        }
        prefixed_lines(lines, "▌ ", "  ")
            .into_iter()
            .map(|line| line.style(user_message_style()))
            .collect()
    }
}

#[derive(Debug)]
struct AgentMessageRenderCache {
    width: u16,
    syntax_theme_revision: u64,
    lines: Arc<Vec<Line<'static>>>,
}

#[derive(Debug)]
pub struct AgentMessageCell {
    markdown: String,
    rendered_cache: Mutex<Option<AgentMessageRenderCache>>,
}

impl AgentMessageCell {
    pub fn new(markdown: String) -> Self {
        Self { markdown, rendered_cache: Mutex::new(None) }
    }

    pub fn rendered_lines(&self, width: u16) -> Arc<Vec<Line<'static>>> {
        let syntax_theme_revision = tui_highlight::syntax_theme_revision();
        {
            let guard = self.rendered_cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = guard.as_ref()
                && cached.width == width
                && cached.syntax_theme_revision == syntax_theme_revision
            {
                return Arc::clone(&cached.lines);
            }
        }
        let mut lines = Vec::new();
        tui_markdown::markdown::append_markdown(
            &self.markdown,
            Some(usize::from(width).saturating_sub(2).max(1)),
            None,
            &mut lines,
        );
        let lines = Arc::new(prefixed_lines(lines, "• ", "  "));
        let mut guard = self.rendered_cache.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(AgentMessageRenderCache {
            width,
            syntax_theme_revision,
            lines: Arc::clone(&lines),
        });
        lines
    }
}

impl HistoryCell for AgentMessageCell {
    fn display_lines(&self, width: u16) -> Vec<Line<'static>> {
        (*self.rendered_lines(width)).clone()
    }
}

#[derive(Debug)]
pub struct PlainHistoryCell {
    label: String,
    text: String,
    style: Style,
}

impl PlainHistoryCell {
    pub fn label(label: &str, text: &str) -> Self {
        Self { label: label.to_string(), text: text.to_string(), style: Style::default().dim() }
    }

    pub fn bullet(label: &str, text: &str) -> Self {
        Self { label: label.to_string(), text: text.to_string(), style: proposed_plan_style() }
    }

    pub fn from_owned_bullet(label: impl Into<String>, text: String) -> Self {
        Self { label: label.into(), text, style: proposed_plan_style() }
    }

    pub fn render_lines_for(
        label: &str,
        text: &str,
        style: Style,
        width: u16,
    ) -> Vec<Line<'static>> {
        let prefix = format!("{label}: ");
        let content_width =
            usize::from(width).saturating_sub(Line::from(prefix.clone()).width()).max(1);
        let lines = text.split('\n').flat_map(|source| {
            let line = Line::from(source.trim_end_matches('\r').to_string());
            adaptive_wrap_line(&line, RtOptions::new(content_width))
                .into_iter()
                .map(|line| tui_render::line_utils::line_to_static(&line))
                .collect::<Vec<_>>()
        });
        lines
            .enumerate()
            .map(|(index, line)| {
                let prefix = if index == 0 { prefix.clone() } else { "  ".to_string() };
                Line::from(vec![Span::styled(prefix, style), Span::styled(line.to_string(), style)])
            })
            .collect()
    }

    pub fn attachment(label: &str, path: Option<&str>) -> Self {
        Self::label(
            "attachment",
            &format!("{label}{}", path.map(|p| format!(" ({p})")).unwrap_or_default()),
        )
    }

    pub fn progress(label: &str, detail: Option<&str>) -> Self {
        Self::label(label, detail.unwrap_or("working"))
    }
}

impl HistoryCell for PlainHistoryCell {
    fn display_lines(&self, width: u16) -> Vec<Line<'static>> {
        Self::render_lines_for(&self.label, &self.text, self.style, width)
    }
}

use std::collections::VecDeque;
use std::path::Path;
use std::time::Duration;
use std::time::Instant;

use crate::markdown_stream::MarkdownStreamCollector;
use tui_render::terminal_hyperlinks::HyperlinkLine;
use tui_render::terminal_hyperlinks::prefix_hyperlink_lines;
use tui_render::terminal_hyperlinks::visible_lines;
pub mod chunking;
mod code_fence;
pub mod commit_tick;
pub mod controller;
mod render;
mod table_holdback;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreamRenderMode {
    Rich,
    Raw,
}

#[derive(Debug)]
pub struct StreamingCell {
    lines: Vec<HyperlinkLine>,
    agent_prefix: Option<bool>,
}

impl StreamingCell {
    fn agent(lines: Vec<HyperlinkLine>, is_first_line: bool) -> Self {
        Self { lines, agent_prefix: Some(is_first_line) }
    }

    fn plan(lines: Vec<HyperlinkLine>) -> Self {
        Self { lines, agent_prefix: None }
    }

    pub fn display_hyperlink_lines(&self, _width: u16) -> Vec<HyperlinkLine> {
        match self.agent_prefix {
            Some(is_first_line) => prefix_hyperlink_lines(
                self.lines.clone(),
                if is_first_line { "• ".into() } else { "  ".into() },
                "  ".into(),
            ),
            None => self.lines.clone(),
        }
    }

    pub fn transcript_lines(&self, width: u16) -> Vec<ratatui::text::Line<'static>> {
        visible_lines(self.display_hyperlink_lines(width))
    }
}

fn raw_lines_from_source(source: &str) -> Vec<ratatui::text::Line<'static>> {
    if source.is_empty() {
        return Vec::new();
    }
    let mut parts = source.split('\n').collect::<Vec<_>>();
    if source.ends_with('\n') {
        parts.pop();
    }
    parts.into_iter().map(|line| ratatui::text::Line::from(line.to_string())).collect()
}

struct QueuedLine {
    line: HyperlinkLine,
    enqueued_at: Instant,
}

pub struct StreamState {
    pub(crate) collector: MarkdownStreamCollector,
    queued_lines: VecDeque<QueuedLine>,
    pub(crate) has_seen_delta: bool,
}

impl StreamState {
    pub fn new(width: Option<usize>, cwd: &Path) -> Self {
        Self {
            collector: MarkdownStreamCollector::new(width, cwd),
            queued_lines: VecDeque::new(),
            has_seen_delta: false,
        }
    }
    pub fn clear(&mut self) {
        self.collector.clear();
        self.queued_lines.clear();
        self.has_seen_delta = false;
    }
    pub fn step(&mut self) -> Vec<HyperlinkLine> {
        self.queued_lines.pop_front().map(|queued| queued.line).into_iter().collect()
    }
    pub fn drain_n(&mut self, max_lines: usize) -> Vec<HyperlinkLine> {
        let end = max_lines.min(self.queued_lines.len());
        self.queued_lines.drain(..end).map(|queued| queued.line).collect()
    }
    pub fn clear_queue(&mut self) {
        self.queued_lines.clear();
    }
    pub fn is_idle(&self) -> bool {
        self.queued_lines.is_empty()
    }
    pub fn queued_len(&self) -> usize {
        self.queued_lines.len()
    }
    pub fn oldest_queued_age(&self, now: Instant) -> Option<Duration> {
        self.queued_lines.front().map(|queued| now.saturating_duration_since(queued.enqueued_at))
    }
    pub fn enqueue(&mut self, lines: Vec<HyperlinkLine>) {
        let now = Instant::now();
        self.queued_lines
            .extend(lines.into_iter().map(|line| QueuedLine { line, enqueued_at: now }));
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;

use tui_markdown::markdown::render_markdown_agent_with_links_and_cwd;
use tui_theme::style::proposed_plan_style;
use tui_render::terminal_hyperlinks::HyperlinkLine;
use tui_render::terminal_hyperlinks::prefix_hyperlink_lines;
use ratatui::prelude::Stylize;
use ratatui::text::Line;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

use super::StreamRenderMode;
use super::StreamState;
use super::StreamingCell;
use super::render::StreamingRender;
use super::render::render_source;
use super::table_holdback::TableHoldbackScanner;
use super::table_holdback::TableHoldbackState;
#[cfg(test)]
use super::table_holdback::table_holdback_state;

struct StreamCore {
    state: StreamState,
    width: Option<usize>,
    render: StreamingRender,
    enqueued_stable_len: usize,
    emitted_stable_len: usize,
    cwd: PathBuf,
    render_mode: StreamRenderMode,
    stable_prefix_len_cache: Option<StablePrefixLenCache>,
    holdback_scanner: TableHoldbackScanner,
}

struct StablePrefixLenCache {
    source_start: usize,
    width: Option<usize>,
    stable_prefix_len: usize,
}

impl StreamCore {
    fn new(width: Option<usize>, cwd: &Path, render_mode: StreamRenderMode) -> Self {
        Self {
            state: StreamState::new(width, cwd),
            width,
            render: StreamingRender::new(),
            enqueued_stable_len: 0,
            emitted_stable_len: 0,
            cwd: cwd.to_path_buf(),
            render_mode,
            stable_prefix_len_cache: None,
            holdback_scanner: TableHoldbackScanner::new(),
        }
    }

    fn push_delta(&mut self, delta: &str) -> bool {
        if !delta.is_empty() {
            self.state.has_seen_delta = true;
        }
        self.state.collector.push_delta(delta);

        let mut enqueued = false;
        if delta.contains('\n')
            && let Some(range) = self.state.collector.commit_complete_source()
        {
            let source = self.state.collector.committed_source();
            let committed_source = &source[range];
            self.holdback_scanner.push_source_chunk(committed_source);
            self.render.append(
                source,
                committed_source,
                self.width,
                self.cwd.as_path(),
                self.render_mode,
            );
            enqueued = self.sync_stable_queue();
        }
        enqueued
    }

    fn finalize_remaining(&mut self) -> (Vec<HyperlinkLine>, String) {
        let source = self.state.collector.finalize_and_take_source();
        let mut rendered = render_source(&source, self.width, self.cwd.as_path(), self.render_mode);
        let remaining = rendered.split_off(self.emitted_stable_len.min(rendered.len()));
        (remaining, source)
    }

    fn tick(&mut self) -> Vec<HyperlinkLine> {
        let step = self.state.step();
        self.emitted_stable_len += step.len();
        step
    }

    fn tick_batch(&mut self, max_lines: usize) -> Vec<HyperlinkLine> {
        if max_lines == 0 {
            return Vec::new();
        }
        let step = self.state.drain_n(max_lines);
        if step.is_empty() {
            return step;
        }
        self.emitted_stable_len += step.len();
        step
    }

    #[inline]
    fn is_idle(&self) -> bool {
        self.state.is_idle()
    }

    #[inline]
    fn queued_lines(&self) -> usize {
        self.state.queued_len()
    }

    #[inline]
    fn oldest_queued_age(&self, now: Instant) -> Option<Duration> {
        self.state.oldest_queued_age(now)
    }

    #[inline]
    fn current_tail_lines(&self) -> Vec<HyperlinkLine> {
        let start = self.enqueued_stable_len.min(self.render.lines.len());
        self.render.lines[start..].to_vec()
    }

    #[inline]
    fn has_tail(&self) -> bool {
        self.enqueued_stable_len < self.render.lines.len()
    }

    fn set_width(&mut self, width: Option<usize>) {
        if self.width == width {
            return;
        }
        let had_pending_queue = self.state.queued_len() > 0;
        let had_live_tail = self.has_tail();
        self.width = width;
        self.state.collector.set_width(width);
        let source = self.state.collector.committed_source();
        if source.is_empty() {
            return;
        }

        self.render.recompute(source, self.width, self.cwd.as_path(), self.render_mode);
        self.emitted_stable_len = self.emitted_stable_len.min(self.render.lines.len());
        if had_pending_queue
            && self.emitted_stable_len == self.render.lines.len()
            && self.emitted_stable_len > 0
        {
            self.emitted_stable_len -= 1;
        }
        self.state.clear_queue();
        if self.emitted_stable_len > 0 && !had_pending_queue && !had_live_tail {
            self.enqueued_stable_len = self.render.lines.len();
            return;
        }
        self.rebuild_stable_queue_from_render();
    }

    fn reset(&mut self) {
        self.state.clear();
        self.render.clear();
        self.enqueued_stable_len = 0;
        self.emitted_stable_len = 0;
        self.stable_prefix_len_cache = None;
        self.holdback_scanner.reset();
    }

    fn set_render_mode(&mut self, render_mode: StreamRenderMode) {
        if self.render_mode == render_mode {
            return;
        }

        let had_pending_queue = self.state.queued_len() > 0;
        let had_live_tail = self.has_tail();
        self.render_mode = render_mode;
        let source = self.state.collector.committed_source();
        if source.is_empty() {
            return;
        }

        self.render.recompute(source, self.width, self.cwd.as_path(), self.render_mode);
        self.emitted_stable_len = self.emitted_stable_len.min(self.render.lines.len());
        if had_pending_queue
            && self.emitted_stable_len == self.render.lines.len()
            && self.emitted_stable_len > 0
        {
            self.emitted_stable_len -= 1;
        }
        self.state.clear_queue();
        if self.emitted_stable_len > 0 && !had_pending_queue && !had_live_tail {
            self.enqueued_stable_len = self.render.lines.len();
            return;
        }
        self.rebuild_stable_queue_from_render();
    }

    fn compute_target_stable_len(&mut self) -> usize {
        let tail_budget = self.active_tail_budget_lines();
        self.render.lines.len().saturating_sub(tail_budget).max(self.emitted_stable_len)
    }

    fn sync_stable_queue(&mut self) -> bool {
        let target_stable_len = self.compute_target_stable_len();

        if target_stable_len < self.enqueued_stable_len {
            self.state.clear_queue();
            if self.emitted_stable_len < target_stable_len {
                self.state.enqueue(
                    self.render.lines[self.emitted_stable_len..target_stable_len].to_vec(),
                );
            }
            self.enqueued_stable_len = target_stable_len;
            return self.state.queued_len() > 0;
        }

        if target_stable_len == self.enqueued_stable_len {
            return false;
        }

        self.state.enqueue(self.render.lines[self.enqueued_stable_len..target_stable_len].to_vec());
        self.enqueued_stable_len = target_stable_len;
        true
    }

    fn rebuild_stable_queue_from_render(&mut self) {
        let target_stable_len = self.compute_target_stable_len();
        self.state.clear_queue();
        if self.emitted_stable_len < target_stable_len {
            self.state
                .enqueue(self.render.lines[self.emitted_stable_len..target_stable_len].to_vec());
        }
        self.enqueued_stable_len = target_stable_len;
    }

    fn active_tail_budget_lines(&mut self) -> usize {
        if self.render_mode == StreamRenderMode::Raw {
            return 0;
        }
        let scan_start = Instant::now();
        let holdback_state = self.holdback_scanner.state();
        let tail_budget = match holdback_state {
            TableHoldbackState::Confirmed { table_start: start }
            | TableHoldbackState::PendingHeader { header_start: start } => {
                self.tail_budget_from_source_start(start)
            }
            TableHoldbackState::None => 0,
        };
        tracing::trace!(
            state = ?holdback_state,
            tail_budget,
            elapsed_us = scan_start.elapsed().as_micros(),
            "table holdback decision",
        );
        tail_budget
    }

    fn tail_budget_from_source_start(&mut self, source_start: usize) -> usize {
        if source_start == 0 {
            return self.render.lines.len();
        }
        let source_start = source_start.min(self.state.collector.committed_source().len());
        let stable_prefix_len = self.stable_prefix_len_for_source_start(source_start);
        self.render.lines.len().saturating_sub(stable_prefix_len)
    }

    fn stable_prefix_len_for_source_start(&mut self, source_start: usize) -> usize {
        if let Some(cache) = &self.stable_prefix_len_cache
            && cache.source_start == source_start
            && cache.width == self.width
        {
            tracing::trace!(
                source_start,
                width = ?self.width,
                stable_prefix_len = cache.stable_prefix_len,
                "table holdback stable-prefix cache hit",
            );
            return cache.stable_prefix_len;
        }

        let render_start = Instant::now();
        let source = self.state.collector.committed_source();
        let stable_prefix_render = render_markdown_agent_with_links_and_cwd(
            &source[..source_start.min(source.len())],
            self.width,
            Some(self.cwd.as_path()),
        );
        let stable_prefix_len = stable_prefix_render.len();
        tracing::trace!(
            source_start,
            width = ?self.width,
            stable_prefix_len,
            elapsed_us = render_start.elapsed().as_micros(),
            "table holdback stable-prefix render",
        );
        self.stable_prefix_len_cache =
            Some(StablePrefixLenCache { source_start, width: self.width, stable_prefix_len });
        stable_prefix_len
    }
}

pub struct StreamController {
    core: StreamCore,
    header_emitted: bool,
}

impl StreamController {
    pub fn new(width: Option<usize>, cwd: &Path, render_mode: StreamRenderMode) -> Self {
        Self { core: StreamCore::new(width, cwd, render_mode), header_emitted: false }
    }

    pub fn push(&mut self, delta: &str) -> bool {
        self.core.push_delta(delta)
    }

    pub fn finalize(&mut self) -> (Option<StreamingCell>, Option<String>) {
        let (remaining, source) = self.core.finalize_remaining();
        if source.is_empty() {
            self.core.reset();
            return (None, None);
        }

        let out = self.emit(remaining);
        self.core.reset();
        (out, Some(source))
    }

    pub fn on_commit_tick(&mut self) -> (Option<StreamingCell>, bool) {
        let step = self.core.tick();
        (self.emit(step), self.core.is_idle())
    }

    pub fn on_commit_tick_batch(
        &mut self,
        max_lines: usize,
    ) -> (Option<StreamingCell>, bool) {
        let step = self.core.tick_batch(max_lines);
        (self.emit(step), self.core.is_idle())
    }

    #[inline]
    pub fn queued_lines(&self) -> usize {
        self.core.queued_lines()
    }

    pub fn oldest_queued_age(&self, now: Instant) -> Option<Duration> {
        self.core.oldest_queued_age(now)
    }

    #[inline]
    pub fn current_tail_lines(&self) -> Vec<HyperlinkLine> {
        self.core.current_tail_lines()
    }

    #[inline]
    pub fn tail_starts_stream(&self) -> bool {
        !self.header_emitted && self.core.enqueued_stable_len == 0
    }

    #[inline]
    pub fn has_live_tail(&self) -> bool {
        self.core.has_tail()
    }

    pub fn clear_queue(&mut self) {
        self.core.state.clear_queue();
        self.core.enqueued_stable_len = self.core.emitted_stable_len;
    }

    pub fn set_width(&mut self, width: Option<usize>) {
        self.core.set_width(width);
    }

    pub fn set_render_mode(&mut self, render_mode: StreamRenderMode) {
        self.core.set_render_mode(render_mode);
    }

    fn emit(&mut self, lines: Vec<HyperlinkLine>) -> Option<StreamingCell> {
        if lines.is_empty() {
            return None;
        }
        Some(StreamingCell::agent(lines, {
            let header_emitted = self.header_emitted;
            self.header_emitted = true;
            !header_emitted
        }))
    }
}

pub struct PlanStreamController {
    core: StreamCore,
    header_emitted: bool,
    top_padding_emitted: bool,
}

impl PlanStreamController {
    pub fn new(width: Option<usize>, cwd: &Path, render_mode: StreamRenderMode) -> Self {
        Self {
            core: StreamCore::new(width, cwd, render_mode),
            header_emitted: false,
            top_padding_emitted: false,
        }
    }

    pub fn push(&mut self, delta: &str) -> bool {
        self.core.push_delta(delta)
    }

    pub fn finalize(&mut self) -> (Option<StreamingCell>, Option<String>) {
        let (remaining, source) = self.core.finalize_remaining();
        if source.is_empty() {
            self.core.reset();
            return (None, None);
        }

        let out = self.emit(remaining, true);
        self.core.reset();
        (out, Some(source))
    }

    pub fn on_commit_tick(&mut self) -> (Option<StreamingCell>, bool) {
        let step = self.core.tick();
        (self.emit(step, false), self.core.is_idle())
    }

    pub fn on_commit_tick_batch(
        &mut self,
        max_lines: usize,
    ) -> (Option<StreamingCell>, bool) {
        let step = self.core.tick_batch(max_lines);
        (self.emit(step, false), self.core.is_idle())
    }

    #[inline]
    pub fn queued_lines(&self) -> usize {
        self.core.queued_lines()
    }

    #[inline]
    pub fn has_live_tail(&self) -> bool {
        self.core.has_tail()
    }

    #[inline]
    pub fn current_tail_lines(&self) -> Vec<HyperlinkLine> {
        self.core.current_tail_lines()
    }

    #[inline]
    pub fn tail_starts_stream(&self) -> bool {
        !self.header_emitted && self.core.enqueued_stable_len == 0
    }

    pub fn current_tail_display_lines(&self) -> Vec<HyperlinkLine> {
        let lines = self.current_tail_lines();
        if lines.is_empty() {
            return Vec::new();
        }
        self.render_display_lines(lines, false)
    }

    pub fn oldest_queued_age(&self, now: Instant) -> Option<Duration> {
        self.core.oldest_queued_age(now)
    }

    pub fn clear_queue(&mut self) {
        self.core.state.clear_queue();
        self.core.enqueued_stable_len = self.core.emitted_stable_len;
    }

    pub fn set_width(&mut self, width: Option<usize>) {
        self.core.set_width(width);
    }

    pub fn set_render_mode(&mut self, render_mode: StreamRenderMode) {
        self.core.set_render_mode(render_mode);
    }

    fn emit(
        &mut self,
        lines: Vec<HyperlinkLine>,
        include_bottom_padding: bool,
    ) -> Option<StreamingCell> {
        if lines.is_empty() && !include_bottom_padding {
            return None;
        }

        let out_lines = self.render_display_lines(lines, include_bottom_padding);
        self.header_emitted = true;
        self.top_padding_emitted = true;

        Some(StreamingCell::plan(out_lines))
    }

    fn render_display_lines(
        &self,
        lines: Vec<HyperlinkLine>,
        include_bottom_padding: bool,
    ) -> Vec<HyperlinkLine> {
        let mut out_lines: Vec<HyperlinkLine> = Vec::with_capacity(4);
        if !self.header_emitted {
            out_lines.push(HyperlinkLine::new(vec!["• ".dim(), "Proposed Plan".bold()].into()));
            out_lines.push(HyperlinkLine::new(Line::from(" ")));
        }

        let mut plan_lines: Vec<HyperlinkLine> = Vec::with_capacity(4);
        if !self.top_padding_emitted {
            plan_lines.push(HyperlinkLine::new(Line::from(" ")));
        }
        plan_lines.extend(lines);
        if include_bottom_padding {
            plan_lines.push(HyperlinkLine::new(Line::from(" ")));
        }

        let plan_style = proposed_plan_style();
        let plan_lines = prefix_hyperlink_lines(plan_lines, "  ".into(), "  ".into())
            .into_iter()
            .map(|line| line.style(plan_style))
            .collect::<Vec<_>>();
        out_lines.extend(plan_lines);
        out_lines
    }
}

#[cfg(test)]
#[path = "controller_tests.rs"]
mod tests;

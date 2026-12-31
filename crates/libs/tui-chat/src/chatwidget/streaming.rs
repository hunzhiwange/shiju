use super::*;
use std::cell::RefCell;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tui_cells::history_cell::{AgentMessageCell, HistoryCell, PlainHistoryCell};
use tui_highlight::syntax_theme_revision;
use tui_render::line_utils::prefix_lines;
use tui_render::terminal_hyperlinks::visible_lines;
use tui_stream::StreamRenderMode;
use tui_stream::streaming::controller::StreamController;
use tui_theme::style::proposed_plan_style;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StreamKind {
    Thinking,
    Answer,
}

#[derive(Default)]
pub(super) struct StreamingState {
    kind: Option<StreamKind>,
    answer: Option<RefCell<StreamingAnswerEngine>>,
    thinking: Option<Arc<Mutex<StreamingThinkingState>>>,
}

impl StreamingState {
    pub(super) fn sync_answer_for_width(&self, width: u16) {
        if let Some(engine) = &self.answer {
            engine.borrow_mut().sync_snapshot(width);
        }
    }
}

struct StreamingAnswerEngine {
    raw_text: String,
    revision: u64,
    controller: Option<StreamController>,
    pushed_len: usize,
    emitted_lines: Vec<Line<'static>>,
    fence_scanned_len: usize,
    open_fence: Option<(u8, usize)>,
    cached_key: Option<(u64, u16, u64)>,
    snapshot: Arc<Mutex<Arc<Vec<Line<'static>>>>>,
}

impl StreamingAnswerEngine {
    fn new(snapshot: Arc<Mutex<Arc<Vec<Line<'static>>>>>) -> Self {
        Self {
            raw_text: String::new(),
            revision: 0,
            controller: None,
            pushed_len: 0,
            emitted_lines: Vec::new(),
            fence_scanned_len: 0,
            open_fence: None,
            cached_key: None,
            snapshot,
        }
    }

    fn push_delta(&mut self, delta: &str) -> bool {
        if delta.is_empty() {
            return false;
        }
        self.raw_text.push_str(delta);
        self.revision = self.revision.wrapping_add(1);
        true
    }

    fn scan_open_fence(&mut self, committed_end: usize) {
        if committed_end <= self.fence_scanned_len {
            return;
        }
        for raw_line in self.raw_text[self.fence_scanned_len..committed_end].lines() {
            let line = raw_line.trim_end_matches('\r');
            let leading_spaces = line.bytes().take_while(|byte| *byte == b' ').count();
            if leading_spaces >= 4 {
                continue;
            }
            let rest = &line[leading_spaces..];
            match self.open_fence {
                None => {
                    let Some(&marker) = rest.as_bytes().first() else {
                        continue;
                    };
                    if marker != b'`' && marker != b'~' {
                        continue;
                    }
                    let len = rest.bytes().take_while(|byte| *byte == marker).count();
                    if len >= 3 && (marker == b'~' || !rest[len..].contains('`')) {
                        self.open_fence = Some((marker, len));
                    }
                }
                Some((marker, min_len)) => {
                    let len = rest.bytes().take_while(|byte| *byte == marker).count();
                    if len >= min_len && rest[len..].trim().is_empty() {
                        self.open_fence = None;
                    }
                }
            }
        }
        self.fence_scanned_len = committed_end;
    }

    fn sync_snapshot(&mut self, width: u16) {
        let width = width.max(1);
        let theme_revision = syntax_theme_revision();
        let cache_key = (self.revision, width, theme_revision);
        if self.cached_key == Some(cache_key) {
            return;
        }

        let content_width = usize::from(width).saturating_sub(2).max(1);
        let needs_rebuild = self.controller.is_none()
            || self.cached_key.is_none_or(|(_, cached_w, cached_theme)| {
                cached_w != width || cached_theme != theme_revision
            });
        if needs_rebuild {
            self.controller = Some(StreamController::new(
                Some(content_width),
                Path::new("/"),
                StreamRenderMode::Rich,
            ));
            self.pushed_len = 0;
            self.emitted_lines.clear();
        }

        let controller = self.controller.as_mut().expect("stream controller initialized");
        if self.pushed_len < self.raw_text.len() {
            let delta = &self.raw_text[self.pushed_len..];
            controller.push(delta);
            self.pushed_len = self.raw_text.len();
            if let (Some(cell), _idle) = controller.on_commit_tick_batch(usize::MAX) {
                self.emitted_lines.extend(cell.transcript_lines(width));
            }
        }

        let mut lines = self.emitted_lines.clone();
        let tail = controller.current_tail_lines();
        if !tail.is_empty() {
            let first_prefix = if lines.is_empty() { "• " } else { "  " };
            lines.extend(prefix_lines(visible_lines(tail), first_prefix.into(), "  ".into()));
        }

        let committed_end = self.raw_text.rfind('\n').map_or(0, |idx| idx + 1);
        self.scan_open_fence(committed_end);
        let incomplete_tail = &self.raw_text[committed_end..];
        if !incomplete_tail.is_empty() {
            let committed_source = &self.raw_text[..committed_end];
            if self.open_fence.is_some() {
                let first_prefix = if lines.is_empty() { "• " } else { "  " };
                let trimmed = incomplete_tail.trim_end_matches('\r');
                lines.extend(prefix_lines(
                    vec![Line::from(trimmed.to_string())],
                    first_prefix.into(),
                    "  ".into(),
                ));
            } else {
                if !lines.is_empty()
                    && committed_source.ends_with("\n\n")
                    && !lines.last().is_some_and(|line| line.to_string().trim().is_empty())
                {
                    lines.push(Line::from("  "));
                }
                let mut pending = Vec::new();
                tui_markdown::markdown::append_markdown(
                    incomplete_tail,
                    Some(content_width),
                    None,
                    &mut pending,
                );
                if !pending.is_empty() {
                    let first_prefix = if lines.is_empty() { "• " } else { "  " };
                    lines.extend(prefix_lines(pending, first_prefix.into(), "  ".into()));
                }
            }
        }

        let cached = Arc::new(lines);
        {
            let mut guard = self.snapshot.lock().unwrap_or_else(|e| e.into_inner());
            *guard = cached;
        }
        self.cached_key = Some(cache_key);
    }

    fn take_final_text(&mut self) -> String {
        if let Some(mut controller) = self.controller.take() {
            let _ = controller.finalize();
        }
        self.emitted_lines.clear();
        self.pushed_len = 0;
        self.fence_scanned_len = 0;
        self.open_fence = None;
        self.cached_key = None;
        {
            let mut guard = self.snapshot.lock().unwrap_or_else(|e| e.into_inner());
            *guard = Arc::new(Vec::new());
        }
        std::mem::take(&mut self.raw_text)
    }
}

struct StreamingAnswerCell {
    snapshot: Arc<Mutex<Arc<Vec<Line<'static>>>>>,
}

impl std::fmt::Debug for StreamingAnswerCell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let guard = self.snapshot.lock().unwrap_or_else(|e| e.into_inner());
        f.debug_struct("StreamingAnswerCell").field("line_count", &guard.len()).finish()
    }
}

impl HistoryCell for StreamingAnswerCell {
    fn display_lines(&self, _width: u16) -> Vec<Line<'static>> {
        let guard = self.snapshot.lock().unwrap_or_else(|e| e.into_inner());
        (**guard).clone()
    }
}

#[derive(Default)]
struct StreamingThinkingState {
    text: String,
    revision: u64,
    cached_key: Option<(u64, u16)>,
    cached_lines: Arc<Vec<Line<'static>>>,
}

impl StreamingThinkingState {
    fn push_delta(&mut self, delta: &str) -> bool {
        if delta.is_empty() {
            return false;
        }
        self.text.push_str(delta);
        self.revision = self.revision.wrapping_add(1);
        true
    }

    fn render_lines(&mut self, width: u16) -> Arc<Vec<Line<'static>>> {
        let width = width.max(1);
        let cache_key = (self.revision, width);
        if self.cached_key == Some(cache_key) {
            return Arc::clone(&self.cached_lines);
        }
        let cached = Arc::new(PlainHistoryCell::render_lines_for(
            "thinking",
            &self.text,
            proposed_plan_style(),
            width,
        ));
        self.cached_lines = Arc::clone(&cached);
        self.cached_key = Some(cache_key);
        cached
    }

    fn take_final_text(&mut self) -> String {
        self.cached_key = None;
        self.cached_lines = Arc::new(Vec::new());
        std::mem::take(&mut self.text)
    }
}

struct StreamingThinkingCell {
    state: Arc<Mutex<StreamingThinkingState>>,
}

impl std::fmt::Debug for StreamingThinkingCell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        f.debug_struct("StreamingThinkingCell").field("text_len", &guard.text.len()).finish()
    }
}

impl HistoryCell for StreamingThinkingCell {
    fn display_lines(&self, width: u16) -> Vec<Line<'static>> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (*guard.render_lines(width)).clone()
    }
}

impl ChatWidget {
    pub fn set_collaboration(&mut self, event: V3DisplayEvent, commit: bool) {
        self.transcript.set_collaboration(event, commit);
    }

    pub fn insert_history(&mut self, index: usize, event: V3DisplayEvent) {
        self.transcript.insert_history(index, event);
    }

    pub(super) fn on_thinking_delta(&mut self, turn_id: &str, delta: String) {
        if !self.accept_turn_event(turn_id, "thinking delta") {
            return;
        }
        self.commit_exec_group();
        self.append_stream_delta(StreamKind::Thinking, delta);
    }

    pub(super) fn on_text_delta(&mut self, turn_id: &str, delta: String) {
        if !self.accept_turn_event(turn_id, "text delta") {
            return;
        }
        self.commit_exec_group();
        self.append_stream_delta(StreamKind::Answer, delta);
    }

    fn append_stream_delta(&mut self, kind: StreamKind, delta: String) {
        if self.streaming.kind.is_some_and(|current| current != kind) {
            self.commit_stream_segment();
        }
        match kind {
            StreamKind::Answer => {
                let newly_created = self.streaming.answer.is_none();
                if newly_created {
                    let snapshot = Arc::new(Mutex::new(Arc::new(Vec::new())));
                    let mut engine = StreamingAnswerEngine::new(Arc::clone(&snapshot));
                    engine.push_delta(&delta);
                    self.streaming.answer = Some(RefCell::new(engine));
                    self.streaming.kind = Some(StreamKind::Answer);
                    self.transcript.set_active_cell(Box::new(StreamingAnswerCell { snapshot }));
                } else if let Some(engine) = &self.streaming.answer {
                    let changed = engine.borrow_mut().push_delta(&delta);
                    self.streaming.kind = Some(StreamKind::Answer);
                    if changed {
                        self.transcript.mark_active_cell_dirty();
                    }
                }
            }
            StreamKind::Thinking => {
                let newly_created = self.streaming.thinking.is_none();
                let state = self
                    .streaming
                    .thinking
                    .get_or_insert_with(|| Arc::new(Mutex::new(StreamingThinkingState::default())));
                let changed = {
                    let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.push_delta(&delta)
                };
                self.streaming.kind = Some(StreamKind::Thinking);
                if newly_created {
                    self.transcript.set_active_cell(Box::new(StreamingThinkingCell {
                        state: Arc::clone(state),
                    }));
                } else if changed {
                    self.transcript.mark_active_cell_dirty();
                }
            }
        }
        self.transcript.set_live_tail_event(None);
    }

    pub(super) fn commit_stream_segment(&mut self) {
        match self.streaming.kind.take() {
            Some(StreamKind::Answer) => {
                let text = self
                    .streaming
                    .answer
                    .take()
                    .map(|engine| engine.into_inner().take_final_text())
                    .unwrap_or_default();
                if !text.is_empty() {
                    self.transcript.set_active_cell(Box::new(AgentMessageCell::new(text)));
                    self.transcript.commit_active_cell();
                } else {
                    self.transcript.set_active_event(None);
                }
            }
            Some(StreamKind::Thinking) => {
                let text = self
                    .streaming
                    .thinking
                    .take()
                    .map(|state| {
                        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.take_final_text()
                    })
                    .unwrap_or_default();
                if !text.is_empty() {
                    self.transcript.set_active_cell(Box::new(PlainHistoryCell::from_owned_bullet(
                        "thinking", text,
                    )));
                    self.transcript.commit_active_cell();
                } else {
                    self.transcript.set_active_event(None);
                }
            }
            None => {}
        }
        self.transcript.set_live_tail_event(None);
    }
}

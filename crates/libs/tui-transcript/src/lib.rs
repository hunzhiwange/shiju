use std::cell::{Cell, RefCell};
use std::sync::Arc;

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use tui_cells::history_cell::{HistoryCell, history_cell_for};
use tui_contracts::event::V3DisplayEvent;

const COMMITTED_HISTORY_LAYOUT_CACHE_CAPACITY: usize = 4;
const DYNAMIC_LINES_CACHE_CAPACITY: usize = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ActiveCellLayoutCacheKey {
    cell_identity: usize,
    revision: u64,
    width: u16,
    syntax_theme_revision: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ActiveCellLayoutCache {
    key: ActiveCellLayoutCacheKey,
    desired_height: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct DynamicLinesCacheKey {
    dynamic_revision: u64,
    width: u16,
    has_committed: bool,
    syntax_theme_revision: u64,
}

#[derive(Debug)]
struct DynamicLinesCache {
    key: DynamicLinesCacheKey,
    lines: Arc<Vec<Line<'static>>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct CommittedHistoryLayoutCacheKey {
    width: u16,
    syntax_theme_revision: u64,
}

#[derive(Debug)]
struct CommittedHistoryLayoutCache {
    key: CommittedHistoryLayoutCacheKey,
    cells: Vec<Vec<Line<'static>>>,
    cell_ranges: Vec<std::ops::Range<usize>>,
    line_count: usize,
    separated_line_count: usize,
}

pub struct TranscriptState {
    committed_history: Vec<Box<dyn HistoryCell>>,
    active_cell: Option<Box<dyn HistoryCell>>,
    collaboration: Option<Box<dyn HistoryCell>>,
    live_tail: Option<Box<dyn HistoryCell>>,
    active_cell_revision: u64,
    dynamic_revision: u64,
    content_revision: u64,
    active_cell_layout: Cell<Option<ActiveCellLayoutCache>>,
    dynamic_lines_cache: RefCell<Vec<DynamicLinesCache>>,
    committed_history_layout: RefCell<Vec<CommittedHistoryLayoutCache>>,
    scroll_top: Cell<usize>,
    follow_bottom: Cell<bool>,
    last_content_height: Cell<usize>,
    last_viewport_height: Cell<usize>,
    last_area: Cell<Rect>,
    last_content_area: Cell<Rect>,
    visible_cells: RefCell<Vec<Vec<String>>>,
    scrollbar_drag_offset: Cell<Option<usize>>,
    selection_anchor: Cell<Option<(u16, u16)>>,
    selection_head: Cell<Option<(u16, u16)>>,
    selecting: Cell<bool>,
    #[cfg(any(test, feature = "test-support"))]
    last_projected_committed_line_count: Cell<usize>,
}

pub enum TranscriptMouseAction {
    None,
    Copy(String),
}

impl Default for TranscriptState {
    fn default() -> Self {
        Self {
            committed_history: Vec::new(),
            active_cell: None,
            collaboration: None,
            live_tail: None,
            active_cell_revision: 0,
            dynamic_revision: 0,
            content_revision: 0,
            active_cell_layout: Cell::new(None),
            dynamic_lines_cache: RefCell::new(Vec::new()),
            committed_history_layout: RefCell::new(Vec::new()),
            scroll_top: Cell::new(0),
            follow_bottom: Cell::new(true),
            last_content_height: Cell::new(0),
            last_viewport_height: Cell::new(1),
            last_area: Cell::new(Rect::ZERO),
            last_content_area: Cell::new(Rect::ZERO),
            visible_cells: RefCell::new(Vec::new()),
            scrollbar_drag_offset: Cell::new(None),
            selection_anchor: Cell::new(None),
            selection_head: Cell::new(None),
            selecting: Cell::new(false),
            #[cfg(any(test, feature = "test-support"))]
            last_projected_committed_line_count: Cell::new(0),
        }
    }
}

impl TranscriptState {
    pub fn active_desired_height(&self, width: u16) -> u16 {
        let Some(cell) = self.active_cell.as_ref() else {
            return 0;
        };
        let key = ActiveCellLayoutCacheKey {
            cell_identity: cell.as_ref() as *const dyn HistoryCell as *const () as usize,
            revision: self.active_cell_revision,
            width,
            syntax_theme_revision: tui_highlight::syntax_theme_revision(),
        };
        if let Some(layout) = self.active_cell_layout.get()
            && layout.key == key
        {
            return layout.desired_height;
        }

        let desired_height = cell.desired_height(width.max(1));
        self.active_cell_layout.set(Some(ActiveCellLayoutCache { key, desired_height }));
        desired_height
    }

    pub fn collaboration(&self) -> Option<&dyn HistoryCell> {
        self.collaboration.as_deref()
    }

    pub fn set_collaboration(&mut self, event: V3DisplayEvent, commit: bool) {
        if commit {
            self.collaboration = None;
            self.bump_dynamic_revision();
            self.push_history(event);
        } else {
            self.collaboration = Some(history_cell_for(&event));
            self.content_revision = self.content_revision.wrapping_add(1);
            self.bump_dynamic_revision();
        }
    }

    pub fn insert_history(&mut self, index: usize, event: V3DisplayEvent) {
        let is_tail_append = index == self.committed_history.len();
        self.committed_history.insert(index, history_cell_for(&event));
        self.content_revision = self.content_revision.wrapping_add(1);
        if !is_tail_append {
            self.invalidate_committed_history_layout();
        }
    }

    pub fn active_cell(&self) -> Option<&dyn HistoryCell> {
        self.active_cell.as_deref()
    }

    pub fn live_tail(&self) -> Option<&dyn HistoryCell> {
        self.live_tail.as_deref()
    }

    pub fn set_active_cell(&mut self, cell: Box<dyn HistoryCell>) {
        self.content_revision = self.content_revision.wrapping_add(1);
        self.active_cell = Some(cell);
        self.bump_active_cell_revision();
    }

    pub fn mark_active_cell_dirty(&mut self) {
        self.content_revision = self.content_revision.wrapping_add(1);
        self.bump_active_cell_revision();
    }

    pub fn push_cell(&mut self, cell: Box<dyn HistoryCell>) {
        self.content_revision = self.content_revision.wrapping_add(1);
        self.committed_history.push(cell);
    }

    pub fn push_history(&mut self, event: V3DisplayEvent) {
        self.content_revision = self.content_revision.wrapping_add(1);
        self.committed_history.push(history_cell_for(&event));
    }

    pub fn set_session_header(&mut self, data: tui_cells::V3SessionDisplayData) {
        self.content_revision = self.content_revision.wrapping_add(1);
        if let Some(cell) = self
            .committed_history
            .iter_mut()
            .find(|cell| cell.as_any().is::<tui_cells::history_cell::SessionHistoryCell>())
        {
            *cell = Box::new(tui_cells::history_cell::SessionHistoryCell::header(data));
        } else {
            self.committed_history
                .insert(0, Box::new(tui_cells::history_cell::SessionHistoryCell::header(data)));
        }
        self.invalidate_committed_history_layout();
    }

    pub fn set_active_event(&mut self, event: Option<V3DisplayEvent>) {
        self.content_revision = self.content_revision.wrapping_add(1);
        self.active_cell = event.as_ref().map(history_cell_for);
        self.bump_active_cell_revision();
    }

    pub fn set_live_tail_event(&mut self, event: Option<V3DisplayEvent>) {
        self.content_revision = self.content_revision.wrapping_add(1);
        self.live_tail = event.as_ref().map(history_cell_for);
        self.bump_dynamic_revision();
    }

    pub fn commit_active_cell(&mut self) {
        self.content_revision = self.content_revision.wrapping_add(1);
        if let Some(cell) = self.active_cell.take() {
            self.committed_history.push(cell);
            self.bump_active_cell_revision();
        }
    }

    fn bump_active_cell_revision(&mut self) {
        self.active_cell_revision = self.active_cell_revision.wrapping_add(1);
        self.active_cell_layout.set(None);
        self.bump_dynamic_revision();
    }

    fn bump_dynamic_revision(&mut self) {
        self.dynamic_revision = self.dynamic_revision.wrapping_add(1);
        self.dynamic_lines_cache.get_mut().clear();
    }

    pub fn dynamic_lines(&self, width: u16, has_committed: bool) -> Arc<Vec<Line<'static>>> {
        let width = width.max(1);
        let key = DynamicLinesCacheKey {
            dynamic_revision: self.dynamic_revision,
            width,
            has_committed,
            syntax_theme_revision: tui_highlight::syntax_theme_revision(),
        };
        {
            let cached = self.dynamic_lines_cache.borrow();
            if let Some(entry) = cached.iter().find(|entry| entry.key == key) {
                return Arc::clone(&entry.lines);
            }
        }
        let mut lines = Vec::new();
        let mut has_previous = has_committed;
        for cell in
            [self.collaboration(), self.active_cell(), self.live_tail()].into_iter().flatten()
        {
            if has_previous {
                lines.push(Line::default());
            }
            lines.extend(cell.display_lines(width));
            has_previous = true;
        }
        let lines = Arc::new(lines);
        let mut cached = self.dynamic_lines_cache.borrow_mut();
        cached.retain(|entry| {
            entry.key.dynamic_revision == key.dynamic_revision
                && entry.key.syntax_theme_revision == key.syntax_theme_revision
        });
        if cached.len() >= DYNAMIC_LINES_CACHE_CAPACITY {
            cached.remove(0);
        }
        cached.push(DynamicLinesCache { key, lines: Arc::clone(&lines) });
        lines
    }

    pub fn content_revision(&self) -> u64 {
        self.content_revision
    }

    pub fn history_len(&self) -> usize {
        self.committed_history.len()
    }

    fn invalidate_committed_history_layout(&mut self) {
        self.committed_history_layout.get_mut().clear();
    }

    fn ensure_committed_layout(&self, width: u16) -> CommittedHistoryLayoutCacheKey {
        let key = CommittedHistoryLayoutCacheKey {
            width,
            syntax_theme_revision: tui_highlight::syntax_theme_revision(),
        };
        let mut cached_layouts = self.committed_history_layout.borrow_mut();
        if let Some(layout) = cached_layouts.iter_mut().find(|cached| cached.key == key) {
            if layout.cells.len() == self.committed_history.len() {
                return key;
            }
            if layout.cells.len() < self.committed_history.len() {
                let start_index = layout.cells.len();
                for (offset, cell) in self.committed_history[start_index..].iter().enumerate() {
                    let index = start_index + offset;
                    let lines = cell.display_lines(width);
                    let start = layout.separated_line_count;
                    let separator = usize::from(index > 0);
                    let end = start + separator + lines.len();
                    layout.line_count += lines.len();
                    layout.separated_line_count = end;
                    layout.cell_ranges.push(start..end);
                    layout.cells.push(lines);
                }
                return key;
            }
            cached_layouts.retain(|cached| cached.key != key);
        }

        let cells: Vec<Vec<Line<'static>>> =
            self.committed_history.iter().map(|cell| cell.display_lines(width)).collect();
        let line_count = cells.iter().map(Vec::len).sum::<usize>();
        let separated_line_count = line_count + cells.len().saturating_sub(1);
        let mut next_line = 0usize;
        let cell_ranges = cells
            .iter()
            .enumerate()
            .map(|(index, cell)| {
                let start = next_line;
                next_line += cell.len() + usize::from(index > 0);
                start..next_line
            })
            .collect();
        cached_layouts
            .retain(|cached| cached.key.syntax_theme_revision == key.syntax_theme_revision);
        if cached_layouts.len() >= COMMITTED_HISTORY_LAYOUT_CACHE_CAPACITY {
            cached_layouts.remove(0);
        }
        cached_layouts.push(CommittedHistoryLayoutCache {
            key,
            cells,
            cell_ranges,
            line_count,
            separated_line_count,
        });
        key
    }

    pub fn committed_line_count(&self, width: u16, separated: bool) -> usize {
        let key = self.ensure_committed_layout(width);
        let cached = self.committed_history_layout.borrow();
        let layout = cached
            .iter()
            .find(|cached| cached.key == key)
            .expect("committed layout cache is initialized");
        if separated { layout.separated_line_count } else { layout.line_count }
    }

    pub fn committed_lines_range(
        &self,
        width: u16,
        separated: bool,
        range: std::ops::Range<usize>,
    ) -> Vec<Line<'static>> {
        let key = self.ensure_committed_layout(width);
        let cached = self.committed_history_layout.borrow();
        let layout = cached
            .iter()
            .find(|cached| cached.key == key)
            .expect("committed layout cache is initialized");
        let mut lines = Vec::with_capacity(range.end.saturating_sub(range.start));
        if separated {
            let first_cell = layout.cell_ranges.partition_point(|cell| cell.end <= range.start);
            for (index, (cell_lines, cell_range)) in
                layout.cells.iter().zip(&layout.cell_ranges).enumerate().skip(first_cell)
            {
                if cell_range.start >= range.end {
                    break;
                }
                let separator_index = cell_range.start;
                if index > 0 && range.contains(&separator_index) {
                    lines.push(Line::default());
                }
                let content_start = cell_range.start + usize::from(index > 0);
                let start = range.start.saturating_sub(content_start).min(cell_lines.len());
                let end = range.end.saturating_sub(content_start).min(cell_lines.len());
                lines.extend(cell_lines[start..end].iter().cloned());
            }
        } else {
            let mut line_index = 0usize;
            for cell_lines in &layout.cells {
                let cell_end = line_index + cell_lines.len();
                if cell_end > range.start && line_index < range.end {
                    let start = range.start.saturating_sub(line_index).min(cell_lines.len());
                    let end = range.end.saturating_sub(line_index).min(cell_lines.len());
                    lines.extend(cell_lines[start..end].iter().cloned());
                }
                line_index = cell_end;
                if line_index >= range.end {
                    break;
                }
            }
        }
        #[cfg(any(test, feature = "test-support"))]
        self.last_projected_committed_line_count.set(lines.len());
        lines
    }

    pub fn committed_lines(&self, width: u16, separated: bool) -> Vec<Line<'static>> {
        let line_count = self.committed_line_count(width, separated);
        self.committed_lines_range(width, separated, 0..line_count)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn last_projected_committed_line_count(&self) -> usize {
        self.last_projected_committed_line_count.get()
    }

    pub fn scroll_lines(&self, delta: isize) {
        let max_top =
            self.last_content_height.get().saturating_sub(self.last_viewport_height.get().max(1));
        let current = if self.follow_bottom.get() { max_top } else { self.scroll_top.get() };
        let next = current.saturating_add_signed(delta).min(max_top);
        self.scroll_top.set(next);
        self.follow_bottom.set(next == max_top);
        self.clear_selection();
    }

    pub fn scroll_page(&self, pages: isize) {
        let lines = isize::try_from(self.last_viewport_height.get().max(1)).unwrap_or(isize::MAX);
        self.scroll_lines(lines.saturating_mul(pages));
    }

    pub fn scroll_to_top(&self) {
        self.scroll_top.set(0);
        self.follow_bottom.set(false);
    }

    pub fn scroll_to_bottom(&self) {
        self.follow_bottom.set(true);
    }

    pub fn viewport_scroll_top(&self, content_height: usize, viewport_height: usize) -> usize {
        let viewport_height = viewport_height.max(1);
        let max_top = content_height.saturating_sub(viewport_height);
        let top =
            if self.follow_bottom.get() { max_top } else { self.scroll_top.get().min(max_top) };
        self.scroll_top.set(top);
        self.last_content_height.set(content_height);
        self.last_viewport_height.set(viewport_height);
        top
    }

    pub fn transcript_lines(&self, width: u16, include_active: bool) -> Vec<Line<'static>> {
        let mut lines = self.committed_lines(width, false);
        if include_active {
            if let Some(cell) = self.collaboration() {
                lines.extend(cell.display_lines(width));
            }
            if let Some(cell) = self.active_cell.as_ref() {
                lines.extend(cell.display_lines(width));
            }
            if let Some(cell) = self.live_tail.as_ref() {
                lines.extend(cell.display_lines(width));
            }
        }
        lines
    }

    pub fn finish_render(&self, area: Rect, content_area: Rect, buf: &mut Buffer) {
        self.last_area.set(area);
        self.last_content_area.set(content_area);
        let visible_cells = content_area
            .rows()
            .map(|row| {
                content_area
                    .columns()
                    .map(|column| buf[(column.x, row.y)].symbol().to_string())
                    .collect()
            })
            .collect();
        *self.visible_cells.borrow_mut() = visible_cells;
        self.render_selection(content_area, buf);
    }

    pub fn handle_mouse_event(&self, event: MouseEvent) -> TranscriptMouseAction {
        match event.kind {
            MouseEventKind::ScrollUp => {
                self.scroll_lines(-3);
                TranscriptMouseAction::None
            }
            MouseEventKind::ScrollDown => {
                self.scroll_lines(3);
                TranscriptMouseAction::None
            }
            MouseEventKind::Down(MouseButton::Left)
                if self.is_scrollbar_point(event.column, event.row) =>
            {
                let Some((thumb_start, thumb_length)) = self.scrollbar_thumb() else {
                    return TranscriptMouseAction::None;
                };
                let area = self.last_area.get();
                let pointer = usize::from(event.row.saturating_sub(area.y));
                let drag_offset = if pointer >= thumb_start
                    && pointer < thumb_start.saturating_add(thumb_length)
                {
                    pointer.saturating_sub(thumb_start)
                } else {
                    thumb_length / 2
                };
                self.scrollbar_drag_offset.set(Some(drag_offset));
                self.scroll_from_pointer(event.row, drag_offset);
                self.clear_selection();
                TranscriptMouseAction::None
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(drag_offset) = self.scrollbar_drag_offset.get() {
                    self.scroll_from_pointer(event.row, drag_offset);
                } else if self.selecting.get() {
                    self.selection_head.set(self.clamp_selection_point(event.column, event.row));
                }
                TranscriptMouseAction::None
            }
            MouseEventKind::Up(MouseButton::Left) => {
                if let Some(drag_offset) = self.scrollbar_drag_offset.take() {
                    self.scroll_from_pointer(event.row, drag_offset);
                    return TranscriptMouseAction::None;
                }
                if !self.selecting.replace(false) {
                    return TranscriptMouseAction::None;
                }
                self.selection_head.set(self.clamp_selection_point(event.column, event.row));
                self.selected_text()
                    .map_or(TranscriptMouseAction::None, TranscriptMouseAction::Copy)
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let Some(point) = self.selection_start_point(event.column, event.row) else {
                    return TranscriptMouseAction::None;
                };
                self.selection_anchor.set(Some(point));
                self.selection_head.set(Some(point));
                self.selecting.set(true);
                TranscriptMouseAction::None
            }
            _ => TranscriptMouseAction::None,
        }
    }

    fn scrollbar_thumb(&self) -> Option<(usize, usize)> {
        let area = self.last_area.get();
        let track_length = usize::from(area.height);
        let content_height = self.last_content_height.get();
        let viewport_height = self.last_viewport_height.get().max(1);
        let max_top = content_height.saturating_sub(viewport_height);
        if track_length == 0 || max_top == 0 {
            return None;
        }
        let thumb_length = viewport_height
            .saturating_mul(track_length)
            .div_ceil(content_height)
            .clamp(1, track_length);
        let travel = track_length.saturating_sub(thumb_length);
        let thumb_start = self.scroll_top.get().min(max_top).saturating_mul(travel) / max_top;
        Some((thumb_start, thumb_length))
    }

    fn is_scrollbar_point(&self, column: u16, row: u16) -> bool {
        let area = self.last_area.get();
        self.scrollbar_thumb().is_some()
            && area.width > 1
            && column == area.right().saturating_sub(1)
            && row >= area.y
            && row < area.bottom()
    }

    fn scroll_from_pointer(&self, row: u16, drag_offset: usize) {
        let Some((_, thumb_length)) = self.scrollbar_thumb() else {
            return;
        };
        let area = self.last_area.get();
        let track_length = usize::from(area.height);
        let travel = track_length.saturating_sub(thumb_length);
        let pointer = usize::from(row.saturating_sub(area.y)).min(track_length.saturating_sub(1));
        let thumb_start = pointer.saturating_sub(drag_offset).min(travel);
        let max_top =
            self.last_content_height.get().saturating_sub(self.last_viewport_height.get().max(1));
        let next = thumb_start
            .saturating_mul(max_top)
            .saturating_add(travel / 2)
            .checked_div(travel)
            .unwrap_or_default();
        self.scroll_top.set(next);
        self.follow_bottom.set(next == max_top);
    }

    fn clamp_selection_point(&self, column: u16, row: u16) -> Option<(u16, u16)> {
        let area = self.last_content_area.get();
        if area.is_empty() {
            return None;
        }
        Some((
            column.clamp(area.x, area.right().saturating_sub(1)),
            row.clamp(area.y, area.bottom().saturating_sub(1)),
        ))
    }

    fn selection_start_point(&self, column: u16, row: u16) -> Option<(u16, u16)> {
        let area = self.last_content_area.get();
        (column >= area.x && column < area.right() && row >= area.y && row < area.bottom())
            .then_some((column, row))
    }

    fn selected_text(&self) -> Option<String> {
        let anchor = self.selection_anchor.get()?;
        let head = self.selection_head.get()?;
        if anchor == head {
            self.clear_selection();
            return None;
        }
        let (start, end) = ordered_points(anchor, head);
        let area = self.last_content_area.get();
        let cells = self.visible_cells.borrow();
        let mut lines = Vec::new();
        for row in start.1..=end.1 {
            let row_index = usize::from(row.saturating_sub(area.y));
            let row_cells = cells.get(row_index)?;
            let first_column = if row == start.1 { start.0 } else { area.x };
            let last_column = if row == end.1 { end.0 } else { area.right().saturating_sub(1) };
            let first = usize::from(first_column.saturating_sub(area.x));
            let last = usize::from(last_column.saturating_sub(area.x));
            let line = row_cells.get(first..=last)?.iter().map(String::as_str).collect::<String>();
            lines.push(line.trim_end().to_string());
        }
        let text = lines.join("\n");
        (!text.is_empty()).then_some(text)
    }

    fn render_selection(&self, area: Rect, buf: &mut Buffer) {
        let (Some(anchor), Some(head)) = (self.selection_anchor.get(), self.selection_head.get())
        else {
            return;
        };
        let (start, end) = ordered_points(anchor, head);
        for row in start.1..=end.1 {
            let first = if row == start.1 { start.0 } else { area.x };
            let last = if row == end.1 { end.0 } else { area.right().saturating_sub(1) };
            for column in first..=last {
                buf[(column, row)].set_style(Style::default().add_modifier(Modifier::REVERSED));
            }
        }
    }

    fn clear_selection(&self) {
        self.selection_anchor.set(None);
        self.selection_head.set(None);
        self.selecting.set(false);
    }
}

fn ordered_points(left: (u16, u16), right: (u16, u16)) -> ((u16, u16), (u16, u16)) {
    if (left.1, left.0) <= (right.1, right.0) { (left, right) } else { (right, left) }
}

#[cfg(test)]
#[path = "transcript_tests.rs"]
mod tests;

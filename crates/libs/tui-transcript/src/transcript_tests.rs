use super::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug)]
struct CountingHistoryCell {
    display_count: Arc<AtomicUsize>,
}

impl HistoryCell for CountingHistoryCell {
    fn display_lines(&self, width: u16) -> Vec<Line<'static>> {
        self.display_count.fetch_add(1, Ordering::Relaxed);
        vec![Line::from(format!("width {width}"))]
    }
}

fn mouse(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
    MouseEvent { kind, column, row, modifiers: crossterm::event::KeyModifiers::NONE }
}

#[test]
fn active_cell_commits_into_history_and_invalidates_layout() {
    let mut state = TranscriptState::default();
    state
        .set_active_event(Some(V3DisplayEvent::Progress { label: "working".into(), detail: None }));
    state.active_cell_layout.set(Some(ActiveCellLayoutCache {
        key: ActiveCellLayoutCacheKey {
            cell_identity: 1,
            revision: state.active_cell_revision,
            width: 80,
            syntax_theme_revision: 0,
        },
        desired_height: 1,
    }));

    state.commit_active_cell();

    assert_eq!(state.committed_history.len(), 1);
    assert!(state.active_cell.is_none());
    assert_eq!(state.active_cell_layout.get(), None);
}

#[test]
fn transcript_lines_join_committed_active_and_live_cells() {
    let mut state = TranscriptState::default();
    state.push_history(V3DisplayEvent::System { text: "committed".into() });
    state.set_active_event(Some(V3DisplayEvent::Progress { label: "active".into(), detail: None }));
    state.set_live_tail_event(Some(V3DisplayEvent::Assistant { markdown: "live".into() }));

    let committed = state
        .transcript_lines(40, false)
        .into_iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let full = state
        .transcript_lines(40, true)
        .into_iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");

    assert!(committed.contains("committed"));
    assert!(!committed.contains("active"));
    assert!(!committed.contains("live"));
    assert!(full.contains("committed"));
    assert!(full.contains("active"));
    assert!(full.contains("live"));
}

#[test]
fn committed_history_reuses_layout_when_render_width_alternates() {
    let display_count = Arc::new(AtomicUsize::new(0));
    let mut state = TranscriptState::default();
    state.push_cell(Box::new(CountingHistoryCell { display_count: display_count.clone() }));

    let first = state.transcript_lines(80, false);
    let _alternate_width = state.transcript_lines(79, false);
    let repeated = state.transcript_lines(80, false);

    assert_eq!(first, repeated);
    assert_eq!(display_count.load(Ordering::Relaxed), 2);
}

#[test]
fn session_header_metadata_updates_in_place() {
    let mut state = TranscriptState::default();
    let display = |title: &str| tui_cells::V3SessionDisplayData {
        version: "0.4.0".into(),
        cwd: "/workspace".into(),
        gateway_endpoint: "127.0.0.1:42617".into(),
        model: "token-plan/qwen3.7-plus".into(),
        permissions: "Default · full access".into(),
        session_id: Some("session-1".into()),
        session_title: Some(title.into()),
        token_usage: tui_cells::V3TokenUsage::default(),
        resumed: true,
    };
    state.push_cell(Box::new(tui_cells::history_cell::SessionHistoryCell::header(display("Old"))));
    state.push_history(V3DisplayEvent::System { text: "history".into() });

    state.set_session_header(display("Generated title"));

    assert_eq!(state.history_len(), 2);
    let rendered = state
        .transcript_lines(80, false)
        .into_iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("session:     Generated title"));
    assert!(!rendered.contains("session:     Old"));
    assert!(rendered.contains("history"));
}

#[test]
fn scrollbar_track_click_and_thumb_drag_update_scroll_position() {
    let state = TranscriptState::default();
    state.last_area.set(Rect::new(0, 0, 20, 10));
    state.last_content_area.set(Rect::new(0, 0, 19, 10));
    state.last_content_height.set(100);
    state.last_viewport_height.set(10);
    state.follow_bottom.set(false);

    state.handle_mouse_event(mouse(MouseEventKind::Down(MouseButton::Left), 19, 5));
    assert_eq!(state.scroll_top.get(), 50);

    state.handle_mouse_event(mouse(MouseEventKind::Drag(MouseButton::Left), 19, 9));
    assert_eq!(state.scroll_top.get(), 90);
    assert!(state.follow_bottom.get());

    state.handle_mouse_event(mouse(MouseEventKind::Up(MouseButton::Left), 19, 9));
    assert_eq!(state.scrollbar_drag_offset.get(), None);
}

#[test]
fn transcript_drag_selects_visible_text_for_copy() {
    let state = TranscriptState::default();
    state.last_area.set(Rect::new(0, 0, 6, 2));
    state.last_content_area.set(Rect::new(0, 0, 5, 2));
    *state.visible_cells.borrow_mut() = ["hello", "world"]
        .into_iter()
        .map(|line| line.chars().map(|character| character.to_string()).collect())
        .collect();

    state.handle_mouse_event(mouse(MouseEventKind::Down(MouseButton::Left), 1, 0));
    state.handle_mouse_event(mouse(MouseEventKind::Drag(MouseButton::Left), 3, 1));
    let result = state.handle_mouse_event(mouse(MouseEventKind::Up(MouseButton::Left), 3, 1));

    assert!(matches!(result, TranscriptMouseAction::Copy(text) if text == "ello\nworl"));
}

#[test]
fn tail_push_and_commit_append_committed_layout_incrementally() {
    let existing_count = Arc::new(AtomicUsize::new(0));
    let appended_count = Arc::new(AtomicUsize::new(0));
    let committed_active_count = Arc::new(AtomicUsize::new(0));

    let mut state = TranscriptState::default();
    for _ in 0..5 {
        state.push_cell(Box::new(CountingHistoryCell { display_count: existing_count.clone() }));
    }

    assert_eq!(state.committed_line_count(80, true), 9);
    assert_eq!(existing_count.load(Ordering::Relaxed), 5);

    state.push_cell(Box::new(CountingHistoryCell { display_count: appended_count.clone() }));
    assert_eq!(state.committed_line_count(80, true), 11);
    assert_eq!(
        existing_count.load(Ordering::Relaxed),
        5,
        "appending a cell must not re-render existing committed cells"
    );
    assert_eq!(appended_count.load(Ordering::Relaxed), 1);

    state.set_active_cell(Box::new(CountingHistoryCell {
        display_count: committed_active_count.clone(),
    }));
    state.commit_active_cell();
    assert_eq!(state.committed_line_count(80, true), 13);
    assert_eq!(existing_count.load(Ordering::Relaxed), 5);
    assert_eq!(appended_count.load(Ordering::Relaxed), 1);
    assert_eq!(committed_active_count.load(Ordering::Relaxed), 1);

    let full = state.committed_lines(80, true);
    assert_eq!(full.len(), 13);
    assert_eq!(full[0].to_string(), "width 80");
    assert_eq!(full[1].to_string(), "");
    assert_eq!(full[12].to_string(), "width 80");

    // Middle insertion must invalidate and rebuild cleanly.
    state.insert_history(1, V3DisplayEvent::System { text: "inserted".into() });
    let after_insert = state.committed_lines(80, true);
    assert_eq!(after_insert.len(), 15);
    assert_eq!(after_insert[2].to_string(), "system: inserted");
    assert_eq!(existing_count.load(Ordering::Relaxed), 10);
}

#[test]
fn dynamic_lines_cache_reuses_arc_until_revision_changes() {
    let display_count = Arc::new(AtomicUsize::new(0));
    let mut state = TranscriptState::default();
    state.set_active_cell(Box::new(CountingHistoryCell { display_count: display_count.clone() }));

    let first = state.dynamic_lines(80, true);
    let second = state.dynamic_lines(80, true);
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(display_count.load(Ordering::Relaxed), 1);

    state.mark_active_cell_dirty();
    let third = state.dynamic_lines(80, true);
    assert!(!Arc::ptr_eq(&first, &third));
    assert_eq!(display_count.load(Ordering::Relaxed), 2);
}

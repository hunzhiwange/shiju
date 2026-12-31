use std::path::PathBuf;
use std::time::{Duration, Instant};

use cli_gateway_transport::gateway::{GatewaySessionSeed, GatewayUiRuntime};
use cli_interaction_state::TuiState;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use vw_gateway_client::{GatewayClient, GatewayEndpoint};
use vw_tui::V3Action;

use crate::app::{
    ActiveRunner, FRAME_INTERVAL, IDLE_POLL_INTERVAL, RenderScheduler, SPINNER_FRAME_INTERVAL,
    V3GatewayApp, apply_ready_terminal_events,
};

fn app() -> V3GatewayApp {
    let client = GatewayClient::new(GatewayEndpoint::new("127.0.0.1", 9)).unwrap();
    let runtime =
        GatewayUiRuntime::new(client, GatewaySessionSeed::new(PathBuf::from("/workspace")));
    V3GatewayApp::new(runtime, TuiState::default())
}

fn key(code: KeyCode) -> Event {
    Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn batch(app: &mut V3GatewayApp, runner: &mut ActiveRunner, events: Vec<Event>) {
    let mut events = events.into_iter();
    apply_ready_terminal_events(app, runner, events.next().unwrap(), || Ok(events.next())).unwrap();
}

fn flush(app: &mut V3GatewayApp) {
    app.widget_mut().flush_paste_burst_if_due(Instant::now() + Duration::from_secs(1));
}

#[test]
fn terminal_req_02_idle_single_key_flushes_without_more_events() {
    let mut app = app();
    batch(&mut app, &mut ActiveRunner::new(), vec![key(KeyCode::Char('a'))]);
    let deadline = app.widget().next_paste_flush_deadline().expect("pending key deadline");
    assert!(app.widget_mut().flush_paste_burst_if_due(deadline));
    assert_eq!(app.widget().draft(), "a");
    assert!(app.widget().next_paste_flush_deadline().is_none());
}

#[test]
fn terminal_req_02_multiline_burst_does_not_start_request() {
    let mut app = app();
    let mut runner = ActiveRunner::new();
    batch(
        &mut app,
        &mut runner,
        vec![
            key(KeyCode::Char('a')),
            key(KeyCode::Char('b')),
            key(KeyCode::Enter),
            key(KeyCode::Char('c')),
        ],
    );
    flush(&mut app);
    assert_eq!(app.widget().draft(), "ab\nc");
    assert!(!runner.has_active_stream());
    app.widget_mut().handle_key_event(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
    assert!(
        matches!(app.widget_mut().handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        V3Action::Submit { text, .. } if text == "ab\nc")
    );
}

#[test]
fn terminal_req_02_bracketed_unicode_paste_stays_local() {
    let mut app = app();
    let mut runner = ActiveRunner::new();
    batch(&mut app, &mut runner, vec![Event::Paste("中文🙂\n第二行".into())]);
    flush(&mut app);
    assert_eq!(app.widget().draft(), "中文🙂\n第二行");
    assert!(!runner.has_active_stream());
}

#[test]
fn terminal_req_02_cancel_discards_pending_input() {
    let mut app = app();
    batch(&mut app, &mut ActiveRunner::new(), vec![key(KeyCode::Char('a')), key(KeyCode::Esc)]);
    flush(&mut app);
    assert_eq!(app.widget().draft(), "");
    assert!(app.widget().next_paste_flush_deadline().is_none());
}

#[test]
fn terminal_req_02_pager_does_not_receive_background_paste() {
    let mut app = app();
    let mut runner = ActiveRunner::new();
    runner.execute_action(&mut app, V3Action::ShowTranscript);
    assert!(runner.has_transcript_pager());
    batch(&mut app, &mut runner, vec![Event::Paste("中文🙂".into()), key(KeyCode::Char('x'))]);
    assert_eq!(app.widget().draft(), "");
}

#[test]
fn terminal_req_02_overlay_suspends_background_flush() {
    let mut app = app();
    batch(&mut app, &mut ActiveRunner::new(), vec![key(KeyCode::Char('a'))]);
    app.widget_mut().show_selection_overlay("test", "选择", vec![]);
    assert!(app.widget().next_paste_flush_deadline().is_none());
    assert!(!app.widget_mut().flush_paste_burst_if_due(Instant::now() + Duration::from_secs(1)));
    app.widget_mut().handle_paste("搜索🙂".into());
    assert_eq!(app.widget().draft(), "");
    app.widget_mut().clear_overlay();
    flush(&mut app);
    assert_eq!(app.widget().draft(), "a");
}

#[test]
fn terminal_req_02_read_error_preserves_pending_input() {
    let mut app = app();
    let error = apply_ready_terminal_events(
        &mut app,
        &mut ActiveRunner::new(),
        key(KeyCode::Char('a')),
        || Err(std::io::Error::other("read failed")),
    )
    .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::Other);
    flush(&mut app);
    assert_eq!(app.widget().draft(), "a");
}

#[test]
fn collab_37_select_attempt_and_escape_without_interrupting() {
    let mut app = app();
    let mut runner = ActiveRunner::new();
    app.state_mut().session.session_id = Some("parent".into());
    let mut view = session_ui_types::CollaborationView::default();
    view.apply_snapshot(crate::bridge_tests::collab_snapshot("running", 1));
    app.project_collaboration(&view);
    app.project_collaboration(&view);
    let before = app.widget().history_len();
    batch(&mut app, &mut runner, vec![key(KeyCode::F(6)), key(KeyCode::Down), key(KeyCode::Enter)]);
    assert!(runner.has_transcript_pager());
    batch(&mut app, &mut runner, vec![key(KeyCode::Esc)]);
    assert!(!runner.has_transcript_pager());
    batch(&mut app, &mut runner, vec![key(KeyCode::F(6)), key(KeyCode::Esc)]);
    assert!(!app.widget().has_overlay());
    view.apply_snapshot(crate::bridge_tests::collab_snapshot("cancelled", 2));
    app.project_collaboration(&view);
    app.project_collaboration(&view);
    assert_eq!(app.widget().history_len(), before + 1);
    let text = app.transcript_lines(100, false).iter().map(ToString::to_string).collect::<String>();
    assert_eq!(text.matches("Returned").count(), 1);
    assert!(text.contains("Cancelled"));
    assert!(!text.contains("private-model"));
}

#[test]
fn collab_37_approval_keeps_focus_and_disconnect_is_not_cancellation() {
    let mut app = app();
    app.state_mut().session.session_id = Some("parent".into());
    let mut view = session_ui_types::CollaborationView::default();
    view.apply_snapshot(crate::bridge_tests::collab_snapshot("running", 1));
    app.project_collaboration(&view);
    app.widget_mut().show_approval(vw_tui::V3ApprovalRequest::new(
        "request",
        vw_tui::V3ApprovalKind::Command,
        "Approve?",
        "command",
        vec![vw_tui::V3ApprovalChoice::new("deny", "Deny", vw_tui::V3ApprovalDecision::Deny)],
    ));
    batch(&mut app, &mut ActiveRunner::new(), vec![key(KeyCode::F(6))]);
    assert!(app.widget().has_overlay());
    assert_eq!(app.widget().selection_surface(), None);
    view.sync_failed();
    app.project_collaboration(&view);
    let text = app.transcript_lines(100, true).iter().map(ToString::to_string).collect::<String>();
    assert!(text.contains("Disconnected"));
    assert!(!text.contains("Cancelled"));
    assert!(!text.contains("Esc stop"));
}

#[test]
fn render_scheduler_skips_idle_draws_and_throttles_streaming_bursts() {
    let start = Instant::now();
    let mut scheduler = RenderScheduler::new((120, 40));

    // Initial frame always renders immediately.
    assert!(scheduler.should_draw(start, false));
    scheduler.record_draw(start);

    // Idle timeouts never trigger redraws.
    for step_ms in [50u64, 100, 500, 5_000] {
        let now = start + Duration::from_millis(step_ms);
        assert_eq!(scheduler.poll_timeout(now, false, false, None), IDLE_POLL_INTERVAL);
        assert!(!scheduler.should_draw(now, false), "idle timeout at {step_ms}ms must not redraw");
    }

    // Streaming bursts within FRAME_INTERVAL coalesce into one frame.
    let burst_start = start + Duration::from_secs(6);
    scheduler.mark_dirty();
    assert!(scheduler.should_draw(burst_start, true));
    scheduler.record_draw(burst_start);

    let mid_frame = burst_start + Duration::from_millis(5);
    scheduler.mark_dirty();
    assert!(
        !scheduler.should_draw(mid_frame, true),
        "dirty frame inside FRAME_INTERVAL should wait"
    );
    assert_eq!(
        scheduler.poll_timeout(mid_frame, false, true, None),
        FRAME_INTERVAL - Duration::from_millis(5)
    );
    assert_eq!(scheduler.poll_timeout(mid_frame, true, true, None), Duration::ZERO);

    let next_frame = burst_start + FRAME_INTERVAL;
    assert!(scheduler.should_draw(next_frame, true));
    scheduler.record_draw(next_frame);

    // Active spinner animates on SPINNER_FRAME_INTERVAL even without new deltas.
    assert!(!scheduler.should_draw(next_frame + Duration::from_millis(45), true));
    assert!(scheduler.should_draw(next_frame + SPINNER_FRAME_INTERVAL, true));
    scheduler.record_draw(next_frame + SPINNER_FRAME_INTERVAL);

    // Resize updates cached terminal dimensions and forces an immediate draw.
    let resize_at = next_frame + SPINNER_FRAME_INTERVAL + Duration::from_millis(1);
    scheduler.note_resize(160, 48);
    assert_eq!(scheduler.terminal_size(), (160, 48));
    assert!(scheduler.should_draw(resize_at, false));
}

#[test]
fn terminal_batch_tracks_resize_and_ignores_mouse_move() {
    let mut app = app();
    let mut runner = ActiveRunner::new();

    let hover = apply_ready_terminal_events(
        &mut app,
        &mut runner,
        Event::Mouse(crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Moved,
            column: 4,
            row: 2,
            modifiers: KeyModifiers::NONE,
        }),
        || Ok(None),
    )
    .unwrap();
    assert_eq!(hover.processed, 1);
    assert!(!hover.mutated);
    assert_eq!(hover.resized_to, None);

    let resized =
        apply_ready_terminal_events(&mut app, &mut runner, Event::Resize(132, 42), || Ok(None))
            .unwrap();
    assert!(resized.mutated);
    assert_eq!(resized.resized_to, Some((132, 42)));
}

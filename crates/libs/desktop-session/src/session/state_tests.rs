use super::{
    EMPTY_SESSION_KEY, SESSION_PREVIEWS_MAX_ENTRIES, SESSION_RUNTIME_STATES_MAX_ENTRIES, State,
};
use crate::message::chat::request::{AcpHistoryReplayMode, ChatSendBehavior, QueueItem};
use crate::session::agent::SessionRuntimeState;
use crate::session::view_cache::ViewSnapshot;
use iced::widget::text_editor;

#[derive(Default)]
struct DummySnapshot;

impl ViewSnapshot for DummySnapshot {
    fn estimated_bytes(&self) -> usize {
        0
    }

    fn content_signature(&self) -> u64 {
        0
    }
}

fn new_state() -> State<(), DummySnapshot> {
    State::new(&serde_json::json!({}), None, Vec::new())
}

fn sample_queue_item() -> QueueItem {
    QueueItem {
        collaboration: None,
        knowledge: None,
        media_model: None,
        created_ms: 1,
        query: "pending prompt".to_string(),
        attachments: Vec::new(),
        root: None,
        model: None,
        reasoning_effort: None,
        acp_test: false,
        acp_model_source: Default::default(),
        acp_native_selection: None,
        acp_agent: None,
        acp_allowed_tools: None,
        agent: None,
        allowed_tools: None,
        require_agent_tool: false,
        acp_force_new_session: false,
        acp_history_mode: AcpHistoryReplayMode::Discard,
        acp_recent_count: 3,
        full_access_enabled: false,
        send_behavior: ChatSendBehavior::Queue,
        request_history_override: None,
        resume_history_only: false,
        workflow_mode_enabled: false,
        goal_mode_enabled: true,
    }
}

#[test]
fn idle_runtime_state_eviction_protects_active_streaming_queued_and_draft_sessions() {
    let mut state = new_state();

    // Insert protected sessions FIRST so they are the oldest entries in LRU order.
    let active_id = "protected-active".to_string();
    state.active_session_id = Some(active_id.clone());
    state.insert_runtime_state(active_id.clone(), SessionRuntimeState::default());

    let streaming_id = "protected-streaming".to_string();
    let mut streaming = SessionRuntimeState::default();
    streaming.request_lifecycle.is_requesting = true;
    state.insert_runtime_state(streaming_id.clone(), streaming);

    let queued_id = "protected-queued".to_string();
    let mut queued = SessionRuntimeState::default();
    queued.request_lifecycle.queue.push(sample_queue_item());
    state.insert_runtime_state(queued_id.clone(), queued);

    let draft_session_id = "protected-draft".to_string();
    let mut draft_runtime = SessionRuntimeState::default();
    draft_runtime.open_draft("/workspace".to_string(), "/workspace".to_string());
    state.insert_runtime_state(draft_session_id.clone(), draft_runtime);

    let unsent_text_id = "protected-unsent-input".to_string();
    let mut unsent_text = SessionRuntimeState::default();
    unsent_text.input_editor = text_editor::Content::with_text("不要丢弃我写了一半的草稿");
    state.insert_runtime_state(unsent_text_id.clone(), unsent_text);

    let parked_id = "protected-parked".to_string();
    state.parked_project_tab_sessions.insert("/workspace/tab-a".to_string(), parked_id.clone());
    state.insert_runtime_state(parked_id.clone(), SessionRuntimeState::default());

    let delta_id = "protected-stream-delta".to_string();
    let mut delta = SessionRuntimeState::default();
    delta.pending_stream_delta = "streaming chunk".to_string();
    state.insert_runtime_state(delta_id.clone(), delta);

    // Fill far beyond SESSION_RUNTIME_STATES_MAX_ENTRIES with idle sessions.
    let idle_total = SESSION_RUNTIME_STATES_MAX_ENTRIES + 12;
    for idx in 0..idle_total {
        state.insert_runtime_state(format!("idle-{idx:02}"), SessionRuntimeState::default());
    }

    assert_eq!(state.session_runtime_states.len(), SESSION_RUNTIME_STATES_MAX_ENTRIES);

    // Every single protected session must survive eviction.
    for protected in [
        EMPTY_SESSION_KEY,
        active_id.as_str(),
        streaming_id.as_str(),
        queued_id.as_str(),
        draft_session_id.as_str(),
        unsent_text_id.as_str(),
        parked_id.as_str(),
        delta_id.as_str(),
    ] {
        assert!(
            state.session_runtime_states.contains_key(protected),
            "protected runtime state {protected} must never be evicted"
        );
    }

    // Oldest idle sessions were evicted while the newest idle sessions remain.
    assert!(!state.session_runtime_states.contains_key("idle-00"));
    assert!(state.session_runtime_states.contains_key(&format!("idle-{:02}", idle_total - 1)));
}

#[test]
fn idle_runtime_state_eviction_never_drops_protected_entries_even_over_limit() {
    let mut state = new_state();

    for idx in 0..6 {
        let mut runtime = SessionRuntimeState::default();
        runtime.input_editor = text_editor::Content::with_text(&format!("draft {idx}"));
        state.session_runtime_states.insert(format!("draft-{idx}"), runtime);
    }

    let evicted = state.evict_idle_runtime_states_to(2);
    assert!(evicted.is_empty());
    assert_eq!(state.session_runtime_states.len(), 7);
}

#[test]
fn session_previews_are_bounded_by_lru_and_preserve_active_session() {
    let mut state = new_state();
    state.active_session_id = Some("preview-000".to_string());

    for idx in 0..(SESSION_PREVIEWS_MAX_ENTRIES + 20) {
        state.insert_session_preview(format!("preview-{idx:03}"), format!("line {idx}"));
    }

    assert_eq!(state.session_previews.len(), SESSION_PREVIEWS_MAX_ENTRIES);
    assert!(state.session_previews.contains_key("preview-000"));
    assert!(!state.session_previews.contains_key("preview-001"));
    assert!(
        state
            .session_previews
            .contains_key(&format!("preview-{:03}", SESSION_PREVIEWS_MAX_ENTRIES + 19))
    );
}

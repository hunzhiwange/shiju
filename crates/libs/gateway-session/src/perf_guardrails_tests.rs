use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, Query};
use axum::http::HeaderMap;
use gateway_instance::host::{HostFuture, InstanceQuery};
use gateway_resumable_stream::{ResumableStreamStore, StreamOpenError, request_signature};
use gateway_types::ApiError;
use serde_json::{Value, json};
use session_engine::runner::tools_parallel::{
    ToolExecutionBatch, execute_concurrent_batch_with, partition_tool_calls,
    tool_spec_is_concurrency_safe,
};
use session_port::llm_raw::LlmRawArtifact;
use session_ui_types as ui_models;
use tool_assembly::ToolSpec;
use vw_api_transport::id::TenantScope;

use crate::message_host::MessageHost;
use crate::raw_commit::{PendingTurnGuard, acknowledge, claim, discard_turn, register};
use crate::ui_host::UiHost;
use crate::ui_ops::session_ui_get;

fn test_tenant(company_id: &str) -> TenantScope {
    TenantScope::new("platform-guardrails", company_id).expect("valid tenant scope")
}

fn multi_step_raw_artifact(session_id: &str, turn_id: &str, steps: &[u32]) -> LlmRawArtifact {
    let rounds: Vec<Value> = steps
        .iter()
        .map(|&step_index| {
            json!({
                "session_id": session_id,
                "step_index": step_index,
                "model": "provider/model",
                "system": ["system"],
                "messages": [{"role": "user", "content": "hello"}],
                "message_sources": [null],
                "request": {"config": {"model": "provider/model"}, "tools": []},
                "output": {"text": format!("step-{step_index}")}
            })
        })
        .collect();
    LlmRawArtifact::from_full_raw_rounds(turn_id, &rounds).expect("valid raw artifact")
}

#[tokio::test]
async fn perf_guardrails_resumable_stream_10k_events_and_bounded_eviction() {
    const TOTAL_EVENTS: u64 = 10_000;

    let tenant = test_tenant("company-stream");
    let store = ResumableStreamStore::new(4, Duration::from_secs(60));
    let signature = request_signature(b"guardrails-10k-chat");
    let mut opened = store
        .open_chat(
            tenant.clone(),
            "chat-10k".into(),
            signature.clone(),
            None,
            Some("ses-10k".into()),
        )
        .expect("open 10k chat stream");
    let producer = opened.producer.take().expect("initial subscriber owns producer");
    let mut live_shared = store
        .open_chat(tenant.clone(), "chat-10k".into(), signature.clone(), Some(0), None)
        .expect("attach shared live subscriber")
        .subscription;

    let publisher = tokio::spawn(async move {
        for seq in 1..=TOTAL_EVENTS {
            let payload = format!(r#"{{"type":"chat.delta","seq":{seq}}}"#);
            assert!(producer.publish(payload, seq == TOTAL_EVENTS));
        }
    });

    let owned_consumer = tokio::spawn(async move {
        let mut expected = 1_u64;
        while let Some(event) = opened.subscription.next().await {
            assert_eq!(event.id, expected);
            expected += 1;
        }
        expected - 1
    });

    let shared_consumer = tokio::spawn(async move {
        let mut expected = 1_u64;
        let mut last_event = None;
        while let Some(event) = live_shared.next_shared().await {
            assert_eq!(event.id, expected);
            if expected == TOTAL_EVENTS {
                last_event = Some(event);
            }
            expected += 1;
        }
        (expected - 1, last_event)
    });

    publisher.await.expect("publisher must finish");
    assert_eq!(owned_consumer.await.expect("owned consumer"), TOTAL_EVENTS);
    let (shared_count, last_live) = shared_consumer.await.expect("shared consumer");
    assert_eq!(shared_count, TOTAL_EVENTS);

    let mut mid_resume = store
        .open_chat(tenant.clone(), "chat-10k".into(), signature, Some(5_000), None)
        .expect("mid-stream resume must succeed")
        .subscription;
    let mut expected = 5_001_u64;
    let mut last_resumed = None;
    while let Some(event) = mid_resume.next_shared().await {
        assert_eq!(event.id, expected);
        if expected == TOTAL_EVENTS {
            last_resumed = Some(event);
        }
        expected += 1;
    }
    assert_eq!(expected, TOTAL_EVENTS + 1);
    assert!(
        Arc::ptr_eq(
            &last_live.expect("last live event").data,
            &last_resumed.expect("last resumed event").data,
        ),
        "resumed subscribers must share Arc<str> event payloads without cloning"
    );

    // Byte-bounded eviction must reject evicted cursors with ResumeUnavailable and keep tail intact.
    let bounded = ResumableStreamStore::with_max_buffered_bytes(2, Duration::from_secs(60), 1024);
    let bounded_sig = request_signature(b"guardrails-bounded-chat");
    let bounded_opened = bounded
        .open_chat(
            tenant.clone(),
            "bounded-1".into(),
            bounded_sig.clone(),
            None,
            Some("ses-bounded".into()),
        )
        .expect("open bounded stream");
    let bounded_producer = bounded_opened.producer.expect("bounded producer");
    let padding = "a".repeat(54);
    for seq in 1..=200_u64 {
        let payload = format!("seq-{seq:05}-{padding}");
        assert_eq!(payload.len(), 64);
        assert!(bounded_producer.publish(payload, seq == 200));
    }

    // 1024 / 64 = 16 events retained: ids 185..=200 (base_id = 185).
    for stale_cursor in [0_u64, 1, 100, 183] {
        assert_eq!(
            bounded
                .open_chat(
                    tenant.clone(),
                    "bounded-1".into(),
                    bounded_sig.clone(),
                    Some(stale_cursor),
                    None,
                )
                .unwrap_err(),
            StreamOpenError::ResumeUnavailable,
            "evicted cursor {stale_cursor} must trigger reconnect fallback"
        );
    }

    let mut boundary_resume = bounded
        .open_chat(tenant.clone(), "bounded-1".into(), bounded_sig.clone(), Some(184), None)
        .expect("cursor immediately before base_id must resume cleanly")
        .subscription;
    let mut replayed_ids = Vec::new();
    while let Some(event) = boundary_resume.next_shared().await {
        replayed_ids.push(event.id);
    }
    assert_eq!(replayed_ids, (185..=200).collect::<Vec<_>>());

    // Completing additional streams past terminal_capacity=2 must evict oldest terminal runs.
    for idx in 2..=4_u32 {
        let req_id = format!("bounded-{idx}");
        let opened = bounded
            .open_chat(tenant.clone(), req_id, bounded_sig.clone(), None, None)
            .expect("open completed run");
        assert!(opened.producer.expect("producer").publish(r#"{"type":"chat.done"}"#, true));
    }

    for evicted in ["bounded-1", "bounded-2"] {
        assert_eq!(
            bounded
                .open_chat(tenant.clone(), evicted.into(), bounded_sig.clone(), Some(0), None)
                .unwrap_err(),
            StreamOpenError::ResumeUnavailable,
            "terminal run {evicted} past capacity must be evicted"
        );
    }
    for retained in ["bounded-3", "bounded-4"] {
        let resumed = bounded
            .open_chat(tenant.clone(), retained.into(), bounded_sig.clone(), Some(0), None)
            .expect("newest terminal runs must remain resumable");
        assert!(resumed.producer.is_none());
    }
    let reopened = bounded
        .open_chat(tenant, "bounded-1".into(), bounded_sig, None, None)
        .expect("evicted terminal run can allocate a fresh producer on reopen");
    assert!(reopened.producer.is_some());
}

#[test]
fn perf_guardrails_pending_raw_commit_releases_on_abnormal_termination() {
    let tenant = test_tenant("company-raw-commit");
    let project_id = format!("proj-guardrails-{}", uuid::Uuid::new_v4());
    let session_id = "ses-raw-guardrail";

    // Case 1: Early error return drops PendingTurnGuard and releases all uncommitted steps.
    let error_turn = format!("turn-error-{}", uuid::Uuid::new_v4());
    let abort_result: Result<(), &'static str> = (|| {
        register(
            &tenant,
            Some(&project_id),
            multi_step_raw_artifact(session_id, &error_turn, &[0, 1]),
        )
        .expect("register raw artifact");
        let _guard = PendingTurnGuard::new(
            tenant.clone(),
            Some(project_id.clone()),
            session_id,
            error_turn.clone(),
        );
        let claimed = claim(
            &tenant,
            Some(&project_id),
            session_id,
            &[(error_turn.clone(), 0), (error_turn.clone(), 1)],
        )
        .expect("claim before error");
        assert_eq!(claimed.expected_steps().len(), 2);
        Err("simulated stream error before commit")
    })();
    assert!(abort_result.is_err());

    let after_error =
        claim(&tenant, Some(&project_id), session_id, &[(error_turn.clone(), 0), (error_turn, 1)])
            .expect("claim after error unwind");
    assert!(after_error.is_empty(), "aborted turn must not leak pending raw commit entries");

    // Case 2: Panic after partial acknowledgement still releases remaining uncommitted steps.
    let panic_turn = format!("turn-panic-{}", uuid::Uuid::new_v4());
    let panic_tenant = tenant.clone();
    let panic_project = project_id.clone();
    let panic_turn_id = panic_turn.clone();
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        register(
            &panic_tenant,
            Some(&panic_project),
            multi_step_raw_artifact(session_id, &panic_turn_id, &[0, 1]),
        )
        .expect("register panic turn");
        let _guard = PendingTurnGuard::new(
            panic_tenant.clone(),
            Some(panic_project.clone()),
            session_id,
            panic_turn_id.clone(),
        );
        let step_zero =
            claim(&panic_tenant, Some(&panic_project), session_id, &[(panic_turn_id, 0)])
                .expect("claim step 0");
        assert_eq!(step_zero.expected_steps().len(), 1);
        acknowledge(&step_zero);
        panic!("simulated stream panic before step 1 commit");
    }));
    assert!(panicked.is_err());

    let after_panic =
        claim(&tenant, Some(&project_id), session_id, &[(panic_turn.clone(), 0), (panic_turn, 1)])
            .expect("claim after panic unwind");
    assert!(after_panic.is_empty(), "panicked turn must release remaining pending raw entries");

    // Case 3: Explicit discard_turn cleans up once and is idempotent.
    let explicit_turn = format!("turn-discard-{}", uuid::Uuid::new_v4());
    register(&tenant, Some(&project_id), multi_step_raw_artifact(session_id, &explicit_turn, &[0]))
        .expect("register discard turn");
    assert!(discard_turn(&tenant, Some(&project_id), session_id, &explicit_turn));
    assert!(!discard_turn(&tenant, Some(&project_id), session_id, &explicit_turn));
    assert!(
        claim(&tenant, Some(&project_id), session_id, &[(explicit_turn, 0)])
            .expect("claim after discard")
            .is_empty()
    );
}

#[tokio::test]
async fn perf_guardrails_session_ui_get_batch_raw_matches_per_step_results() {
    static BATCH_CALLS: AtomicUsize = AtomicUsize::new(0);
    static BATCH_TURN_STEP_CALLS: AtomicUsize = AtomicUsize::new(0);
    static BATCH_LEGACY_STEP_CALLS: AtomicUsize = AtomicUsize::new(0);
    static PER_STEP_TURN_CALLS: AtomicUsize = AtomicUsize::new(0);
    static PER_STEP_LEGACY_CALLS: AtomicUsize = AtomicUsize::new(0);

    fn fixture_session(id: &str) -> ui_models::ChatSession {
        let make_step = |index: u32, turn_id: Option<&str>| ui_models::ChatSessionStep {
            index,
            turn_id: turn_id.map(str::to_owned),
            started_ms: u64::from(index) * 10 + 1,
            finished_ms: Some(u64::from(index) * 10 + 5),
            start_snapshot_path: None,
            finish_snapshot_path: None,
            usage: ui_models::TokenUsage::default(),
            cost_usd: None,
            finish_reason: Some("stop".to_string()),
            model: Some("provider/model".to_string()),
            tool_timings: Vec::new(),
        };
        ui_models::ChatSession {
            id: id.to_string(),
            title: "Multi-step raw consistency".to_string(),
            messages: Vec::new(),
            message_ids: Vec::new(),
            calls: Vec::new(),
            steps: vec![
                make_step(0, Some("turn-1")),
                make_step(1, Some("turn-1")),
                make_step(2, Some("turn-2")),
                make_step(3, None),
                make_step(4, Some("turn-3")),
            ],
            created_ms: 1,
            updated_ms: 50,
        }
    }

    fn raw_map() -> HashMap<(String, u32), Value> {
        HashMap::from([
            (("turn-1".to_string(), 0), json!({"turn": "turn-1", "step": 0, "tokens": 11})),
            (("turn-1".to_string(), 1), json!({"turn": "turn-1", "step": 1, "tokens": 22})),
            (("turn-2".to_string(), 2), json!({"turn": "turn-2", "step": 2, "tokens": 33})),
            (("legacy-step-3".to_string(), 3), json!({"legacy": true, "step": 3})),
        ])
    }

    struct BatchRawHost;
    struct PerStepRawHost;

    impl MessageHost for BatchRawHost {
        fn current_tenant_scope() -> TenantScope {
            TenantScope::default()
        }
        fn resolve_directory(_: &InstanceQuery, _: &HeaderMap) -> String {
            "/workspace/guardrails".to_string()
        }
        fn with_tenant_instance<T: Send + 'static>(
            _: TenantScope,
            _: String,
            action: impl FnOnce() -> HostFuture<Result<T, ApiError>> + Send + 'static,
        ) -> HostFuture<Result<T, ApiError>> {
            action()
        }
    }

    impl MessageHost for PerStepRawHost {
        fn current_tenant_scope() -> TenantScope {
            TenantScope::default()
        }
        fn resolve_directory(_: &InstanceQuery, _: &HeaderMap) -> String {
            "/workspace/guardrails".to_string()
        }
        fn with_tenant_instance<T: Send + 'static>(
            _: TenantScope,
            _: String,
            action: impl FnOnce() -> HostFuture<Result<T, ApiError>> + Send + 'static,
        ) -> HostFuture<Result<T, ApiError>> {
            action()
        }
    }

    impl UiHost for BatchRawHost {
        fn current_session_scope() -> Option<String> {
            Some("proj-guardrails".to_string())
        }
        fn apply_session_message_delta_scoped_for_tenant(
            _: &TenantScope,
            _: &ui_models::SessionMessageDelta,
            _: Option<&str>,
        ) -> anyhow::Result<session_store::SessionMessageDeltaResult> {
            unreachable!()
        }
        fn load_archived_session_ids_scoped_for_tenant(
            _: &TenantScope,
            _: Option<&str>,
        ) -> HashSet<String> {
            HashSet::new()
        }
        fn load_llm_raw_step_indices_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            _: Option<&str>,
        ) -> std::io::Result<Vec<u32>> {
            Ok(vec![0, 1, 2, 3])
        }
        fn load_llm_raw_step_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            step_index: u32,
            _: Option<&str>,
        ) -> std::io::Result<Option<Value>> {
            BATCH_LEGACY_STEP_CALLS.fetch_add(1, Ordering::Relaxed);
            Ok(raw_map().remove(&(format!("legacy-step-{step_index}"), step_index)))
        }
        fn load_llm_raw_turn_step_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            turn_id: &str,
            step_index: u32,
            _: Option<&str>,
        ) -> std::io::Result<Option<Value>> {
            BATCH_TURN_STEP_CALLS.fetch_add(1, Ordering::Relaxed);
            Ok(raw_map().remove(&(turn_id.to_owned(), step_index)))
        }
        fn load_llm_raw_all_turn_steps_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            _: Option<&str>,
        ) -> Option<std::io::Result<HashMap<(String, u32), Value>>> {
            BATCH_CALLS.fetch_add(1, Ordering::Relaxed);
            Some(Ok(raw_map()))
        }
        fn load_session_agent_identity_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            _: Option<&str>,
        ) -> std::io::Result<Option<vw_api_chat_identity::SessionAgentIdentity>> {
            Ok(None)
        }
        fn load_session_any_for_tenant(_: &TenantScope, _: &str) -> Option<ui_models::ChatSession> {
            None
        }
        fn load_session_message_page_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            _: Option<&str>,
            _: Option<u64>,
            _: usize,
        ) -> anyhow::Result<ui_models::SessionMessagePage> {
            Ok(ui_models::SessionMessagePage { records: Vec::new(), has_more: false })
        }
        fn load_session_meta_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            _: Option<&str>,
        ) -> anyhow::Result<Option<ui_models::ChatSessionMeta>> {
            Ok(None)
        }
        fn load_session_scoped_for_tenant(
            _: &TenantScope,
            id: &str,
            _: Option<&str>,
        ) -> Option<ui_models::ChatSession> {
            Some(fixture_session(id))
        }
        fn load_session_ui_meta_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            _: &str,
        ) -> anyhow::Result<Option<ui_models::ChatSessionMeta>> {
            Ok(None)
        }
        fn load_sessions_scoped_for_tenant(
            _: &TenantScope,
            _: Option<&str>,
        ) -> Vec<ui_models::ChatSessionMeta> {
            Vec::new()
        }
        fn resolve_session_scope_id_for_tenant(
            _: &TenantScope,
            _: Option<&str>,
            _: Option<&str>,
        ) -> Option<String> {
            Some("proj-guardrails".to_string())
        }
        fn save_archived_session_ids_scoped_for_tenant(
            _: &TenantScope,
            _: &HashSet<String>,
            _: Option<&str>,
        ) {
        }
        fn save_session_ui_content_scoped_for_tenant(
            _: &TenantScope,
            _: &ui_models::ChatSession,
            _: Option<&str>,
        ) -> anyhow::Result<PathBuf> {
            unreachable!()
        }
        fn session_file_path(_: &str) -> Option<PathBuf> {
            None
        }
        fn session_preview_meta_for_tenant(
            _: &TenantScope,
            _: &str,
        ) -> Option<ui_models::ChatSessionMeta> {
            None
        }
        fn set_session_scope(_: Option<&str>) {}
        async fn settings(
            _: &str,
            _: &str,
        ) -> anyhow::Result<session_engine::binding_store::SessionSettings> {
            unreachable!()
        }
        fn reserve(_: &TenantScope, _: &str, _: &str, _: &str, _: u64) -> anyhow::Result<()> {
            Ok(())
        }
    }

    impl UiHost for PerStepRawHost {
        fn current_session_scope() -> Option<String> {
            Some("proj-guardrails".to_string())
        }
        fn apply_session_message_delta_scoped_for_tenant(
            _: &TenantScope,
            _: &ui_models::SessionMessageDelta,
            _: Option<&str>,
        ) -> anyhow::Result<session_store::SessionMessageDeltaResult> {
            unreachable!()
        }
        fn load_archived_session_ids_scoped_for_tenant(
            _: &TenantScope,
            _: Option<&str>,
        ) -> HashSet<String> {
            HashSet::new()
        }
        fn load_llm_raw_step_indices_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            _: Option<&str>,
        ) -> std::io::Result<Vec<u32>> {
            Ok(vec![0, 1, 2, 3])
        }
        fn load_llm_raw_step_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            step_index: u32,
            _: Option<&str>,
        ) -> std::io::Result<Option<Value>> {
            PER_STEP_LEGACY_CALLS.fetch_add(1, Ordering::Relaxed);
            Ok(raw_map().remove(&(format!("legacy-step-{step_index}"), step_index)))
        }
        fn load_llm_raw_turn_step_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            turn_id: &str,
            step_index: u32,
            _: Option<&str>,
        ) -> std::io::Result<Option<Value>> {
            PER_STEP_TURN_CALLS.fetch_add(1, Ordering::Relaxed);
            Ok(raw_map().remove(&(turn_id.to_owned(), step_index)))
        }
        fn load_session_agent_identity_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            _: Option<&str>,
        ) -> std::io::Result<Option<vw_api_chat_identity::SessionAgentIdentity>> {
            Ok(None)
        }
        fn load_session_any_for_tenant(_: &TenantScope, _: &str) -> Option<ui_models::ChatSession> {
            None
        }
        fn load_session_message_page_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            _: Option<&str>,
            _: Option<u64>,
            _: usize,
        ) -> anyhow::Result<ui_models::SessionMessagePage> {
            Ok(ui_models::SessionMessagePage { records: Vec::new(), has_more: false })
        }
        fn load_session_meta_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            _: Option<&str>,
        ) -> anyhow::Result<Option<ui_models::ChatSessionMeta>> {
            Ok(None)
        }
        fn load_session_scoped_for_tenant(
            _: &TenantScope,
            id: &str,
            _: Option<&str>,
        ) -> Option<ui_models::ChatSession> {
            Some(fixture_session(id))
        }
        fn load_session_ui_meta_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            _: &str,
        ) -> anyhow::Result<Option<ui_models::ChatSessionMeta>> {
            Ok(None)
        }
        fn load_sessions_scoped_for_tenant(
            _: &TenantScope,
            _: Option<&str>,
        ) -> Vec<ui_models::ChatSessionMeta> {
            Vec::new()
        }
        fn resolve_session_scope_id_for_tenant(
            _: &TenantScope,
            _: Option<&str>,
            _: Option<&str>,
        ) -> Option<String> {
            Some("proj-guardrails".to_string())
        }
        fn save_archived_session_ids_scoped_for_tenant(
            _: &TenantScope,
            _: &HashSet<String>,
            _: Option<&str>,
        ) {
        }
        fn save_session_ui_content_scoped_for_tenant(
            _: &TenantScope,
            _: &ui_models::ChatSession,
            _: Option<&str>,
        ) -> anyhow::Result<PathBuf> {
            unreachable!()
        }
        fn session_file_path(_: &str) -> Option<PathBuf> {
            None
        }
        fn session_preview_meta_for_tenant(
            _: &TenantScope,
            _: &str,
        ) -> Option<ui_models::ChatSessionMeta> {
            None
        }
        fn set_session_scope(_: Option<&str>) {}
        async fn settings(
            _: &str,
            _: &str,
        ) -> anyhow::Result<session_engine::binding_store::SessionSettings> {
            unreachable!()
        }
        fn reserve(_: &TenantScope, _: &str, _: &str, _: &str, _: u64) -> anyhow::Result<()> {
            Ok(())
        }
    }

    BATCH_CALLS.store(0, Ordering::Relaxed);
    BATCH_TURN_STEP_CALLS.store(0, Ordering::Relaxed);
    BATCH_LEGACY_STEP_CALLS.store(0, Ordering::Relaxed);
    PER_STEP_TURN_CALLS.store(0, Ordering::Relaxed);
    PER_STEP_LEGACY_CALLS.store(0, Ordering::Relaxed);

    let Json(batch_loaded) = session_ui_get::<BatchRawHost>(
        Path("ses-consistency".to_string()),
        Query(InstanceQuery { directory: Some("/workspace/guardrails".to_string()) }),
        HeaderMap::new(),
    )
    .await
    .expect("batch session_ui_get should succeed");
    let Json(per_step_loaded) = session_ui_get::<PerStepRawHost>(
        Path("ses-consistency".to_string()),
        Query(InstanceQuery { directory: Some("/workspace/guardrails".to_string()) }),
        HeaderMap::new(),
    )
    .await
    .expect("per-step session_ui_get should succeed");

    let batch_json = serde_json::to_value(batch_loaded.expect("batch session")).expect("serialize");
    let per_step_json =
        serde_json::to_value(per_step_loaded.expect("per-step session")).expect("serialize");
    assert_eq!(
        batch_json, per_step_json,
        "batch raw lookup must match per-step lookup output across multi-turn and legacy steps"
    );

    assert_eq!(BATCH_CALLS.load(Ordering::Relaxed), 1);
    assert_eq!(BATCH_TURN_STEP_CALLS.load(Ordering::Relaxed), 0);
    assert_eq!(BATCH_LEGACY_STEP_CALLS.load(Ordering::Relaxed), 0);
    assert_eq!(PER_STEP_TURN_CALLS.load(Ordering::Relaxed), 4);
    assert_eq!(PER_STEP_LEGACY_CALLS.load(Ordering::Relaxed), 1);

    let steps = batch_json["steps"].as_array().expect("steps array");
    assert_eq!(steps.len(), 5);
    assert_eq!(steps[0]["llm_raw"]["tokens"], 11);
    assert_eq!(steps[1]["llm_raw"]["tokens"], 22);
    assert_eq!(steps[2]["llm_raw"]["tokens"], 33);
    assert_eq!(steps[3]["llm_raw"]["legacy"], true);
    assert!(steps[4].get("llm_raw").is_none());
}

#[test]
fn perf_guardrails_session_engine_parallel_tool_partition_and_ordered_execution() {
    let mut read_spec = ToolSpec::new("read", "read file", json!({}));
    read_spec.read_only = true;
    read_spec.concurrency_safe = true;

    let mut write_spec = ToolSpec::new("write", "write file", json!({}));
    write_spec.read_only = false;
    write_spec.concurrency_safe = false;

    let mut destructive_spec = ToolSpec::new("delete", "delete file", json!({}));
    destructive_spec.read_only = true;
    destructive_spec.concurrency_safe = true;
    destructive_spec.destructive = true;

    let mut interactive_spec = ToolSpec::new("question", "ask user", json!({}));
    interactive_spec.read_only = true;
    interactive_spec.concurrency_safe = true;
    interactive_spec.requires_user_interaction = true;

    assert!(tool_spec_is_concurrency_safe(&read_spec));
    assert!(!tool_spec_is_concurrency_safe(&write_spec));
    assert!(!tool_spec_is_concurrency_safe(&destructive_spec));
    assert!(!tool_spec_is_concurrency_safe(&interactive_spec));

    let calls = [
        ("read-0", true),
        ("read-1", true),
        ("read-2", true),
        ("write-3", false),
        ("read-4", true),
        ("read-5", true),
    ];
    let batches = partition_tool_calls(&calls, |(_, safe)| *safe);
    assert_eq!(
        batches,
        vec![
            ToolExecutionBatch { parallel: true, range: 0..3 },
            ToolExecutionBatch { parallel: false, range: 3..4 },
            ToolExecutionBatch { parallel: true, range: 4..6 },
        ]
    );

    let items = ["a", "b", "c", "d"];
    let barrier = Barrier::new(items.len());
    let in_flight = AtomicUsize::new(0);
    let peak_concurrency = AtomicUsize::new(0);

    let results = execute_concurrent_batch_with(&items, 4, |index, item| {
        let active = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        peak_concurrency.fetch_max(active, Ordering::SeqCst);
        barrier.wait();
        in_flight.fetch_sub(1, Ordering::SeqCst);
        (index, format!("result-{item}"))
    });

    assert_eq!(
        peak_concurrency.load(Ordering::SeqCst),
        items.len(),
        "concurrency-safe tool batch must execute in parallel across workers"
    );
    assert_eq!(
        results,
        vec![
            (0, "result-a".to_string()),
            (1, "result-b".to_string()),
            (2, "result-c".to_string()),
            (3, "result-d".to_string()),
        ]
    );
}

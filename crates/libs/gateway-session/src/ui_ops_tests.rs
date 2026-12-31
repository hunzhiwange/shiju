use super::*;

#[test]
fn session_message_delta_storage_failures_remain_retryable() {
    for code in [rusqlite::ffi::SQLITE_BUSY, rusqlite::ffi::SQLITE_LOCKED] {
        let error = anyhow::Error::new(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(code),
            None,
        ))
        .context("persist session message delta");
        let response = session_message_delta_api_error(error);
        assert_eq!(response.status, axum::http::StatusCode::INTERNAL_SERVER_ERROR);
    }
}

#[test]
fn session_message_delta_domain_errors_preserve_client_status() {
    use axum::http::StatusCode;
    use session_store::SessionMessageDeltaError;

    for (error, expected) in [
        (SessionMessageDeltaError::Invalid("duplicate sequence".into()), StatusCode::BAD_REQUEST),
        (SessionMessageDeltaError::Conflict("stale version".into()), StatusCode::CONFLICT),
        (SessionMessageDeltaError::NotFound, StatusCode::NOT_FOUND),
    ] {
        let error = anyhow::Error::new(error).context("apply session delta");
        assert_eq!(session_message_delta_api_error(error).status, expected);
    }
}

#[tokio::test]
async fn session_ui_get_uses_batch_raw_lookup_without_per_step_queries() {
    use std::collections::{HashMap, HashSet};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use vw_api_transport::TenantScope;

    static BATCH_CALLS: AtomicUsize = AtomicUsize::new(0);
    static SINGLE_TURN_STEP_CALLS: AtomicUsize = AtomicUsize::new(0);

    struct BatchRawUiHost;

    impl crate::message_host::MessageHost for BatchRawUiHost {
        fn current_tenant_scope() -> TenantScope {
            TenantScope::default()
        }
        fn resolve_directory(_: &InstanceQuery, _: &HeaderMap) -> String {
            "/workspace/project".to_string()
        }
        fn with_tenant_instance<T: Send + 'static>(
            _: TenantScope,
            _: String,
            action: impl FnOnce() -> gateway_instance::host::HostFuture<Result<T, ApiError>>
            + Send
            + 'static,
        ) -> gateway_instance::host::HostFuture<Result<T, ApiError>> {
            action()
        }
    }

    impl UiHost for BatchRawUiHost {
        fn current_session_scope() -> Option<String> {
            Some("proj-1".to_string())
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
            Ok(vec![0, 1])
        }
        fn load_llm_raw_step_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            _: u32,
            _: Option<&str>,
        ) -> std::io::Result<Option<Value>> {
            Ok(None)
        }
        fn load_llm_raw_turn_step_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            _: &str,
            _: u32,
            _: Option<&str>,
        ) -> std::io::Result<Option<Value>> {
            SINGLE_TURN_STEP_CALLS.fetch_add(1, Ordering::Relaxed);
            Ok(None)
        }
        fn load_llm_raw_all_turn_steps_scoped_for_tenant(
            _: &TenantScope,
            _: &str,
            _: Option<&str>,
        ) -> Option<std::io::Result<HashMap<(String, u32), Value>>> {
            BATCH_CALLS.fetch_add(1, Ordering::Relaxed);
            Some(Ok(HashMap::from([
                (("turn-1".to_string(), 0), serde_json::json!({"step": 0})),
                (("turn-1".to_string(), 1), serde_json::json!({"step": 1})),
            ])))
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
            Some(ui_models::ChatSession {
                id: id.to_string(),
                title: "Batch Test".to_string(),
                messages: Vec::new(),
                message_ids: Vec::new(),
                calls: Vec::new(),
                steps: vec![
                    ui_models::ChatSessionStep {
                        index: 0,
                        turn_id: Some("turn-1".to_string()),
                        started_ms: 1,
                        finished_ms: Some(2),
                        start_snapshot_path: None,
                        finish_snapshot_path: None,
                        usage: ui_models::TokenUsage::default(),
                        cost_usd: None,
                        finish_reason: Some("stop".to_string()),
                        model: None,
                        tool_timings: Vec::new(),
                    },
                    ui_models::ChatSessionStep {
                        index: 1,
                        turn_id: Some("turn-1".to_string()),
                        started_ms: 3,
                        finished_ms: Some(4),
                        start_snapshot_path: None,
                        finish_snapshot_path: None,
                        usage: ui_models::TokenUsage::default(),
                        cost_usd: None,
                        finish_reason: Some("stop".to_string()),
                        model: None,
                        tool_timings: Vec::new(),
                    },
                ],
                created_ms: 1,
                updated_ms: 4,
            })
        }
        fn load_session_ui_meta_scoped_for_tenant(
            _: &TenantScope,
            id: &str,
            _: &str,
        ) -> anyhow::Result<Option<ui_models::ChatSessionMeta>> {
            Ok(Some(ui_models::ChatSessionMeta {
                id: id.to_string(),
                title: "Batch Test".to_string(),
                updated_ms: 4,
                message_count: 5,
                call_count: 0,
                last_content: None,
            }))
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
            Some("proj-1".to_string())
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
    SINGLE_TURN_STEP_CALLS.store(0, Ordering::Relaxed);

    let Json(loaded) = session_ui_get::<BatchRawUiHost>(
        Path("ses-batch".to_string()),
        Query(InstanceQuery { directory: Some("/workspace/project".to_string()) }),
        HeaderMap::new(),
    )
    .await
    .expect("session_ui_get should succeed");
    let loaded = loaded.expect("session should exist");
    assert_eq!(BATCH_CALLS.load(Ordering::Relaxed), 1);
    assert_eq!(SINGLE_TURN_STEP_CALLS.load(Ordering::Relaxed), 0);
    assert_eq!(loaded.steps.len(), 2);
    assert_eq!(loaded.steps[0].llm_raw, Some(serde_json::json!({"step": 0})));
    assert_eq!(loaded.steps[1].llm_raw, Some(serde_json::json!({"step": 1})));

    let Json(page) = session_ui_messages::<BatchRawUiHost>(
        Path("ses-batch".to_string()),
        Query(GatewaySessionMessagePageQuery {
            directory: Some("/workspace/project".to_string()),
            cursor: None,
            limit: Some(10),
            ..Default::default()
        }),
        HeaderMap::new(),
    )
    .await
    .expect("session_ui_messages should succeed");
    assert_eq!(page.total_count, 5);
    assert!(page.items.is_empty());
}

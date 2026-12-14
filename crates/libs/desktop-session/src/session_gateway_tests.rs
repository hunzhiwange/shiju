#[cfg(not(target_arch = "wasm32"))]
async fn stop_stub(
    status: &'static str,
    body: &'static str,
    tenant: vw_api_transport::TenantScope,
) -> (vw_gateway_client::GatewayClient, tokio::task::JoinHandle<String>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener =
        tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("stop stub should bind");
    let port = listener.local_addr().expect("stop stub address").port();
    let handle = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("stop request should connect");
        let mut request = Vec::new();
        let mut buffer = [0_u8; 4096];
        loop {
            let read = stream.read(&mut buffer).await.expect("stop request should be readable");
            if read == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..read]);
            if request.windows(4).any(|window| window == b"\r\n\r\n") {
                break;
            }
        }
        let response = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).await.expect("stop response should be written");
        String::from_utf8(request).expect("stop request should be utf8")
    });
    let endpoint =
        gateway_endpoint::GatewayEndpoint::new("127.0.0.1", port).with_tenant_scope(tenant);
    let client = vw_gateway_client::GatewayClient::new(endpoint).expect("stop client should build");
    (client, handle)
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn session_open_requests_summary_and_latest_page_only() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let mut requests = Vec::new();
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            let mut buffer = [0_u8; 4096];
            loop {
                let read = stream.read(&mut buffer).await.unwrap();
                bytes.extend_from_slice(&buffer[..read]);
                if read == 0 || bytes.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            let request = String::from_utf8(bytes).unwrap();
            let body = if request.contains("/ui/summary") {
                r#"{"id":"session-page","title":"Paged","updated_ms":42,"message_count":10000,"call_count":0}"#
            } else {
                r#"{"items":[],"total_count":10000}"#
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
            requests.push(request);
        }
        requests
    });
    let client = vw_gateway_client::GatewayClient::new(gateway_endpoint::GatewayEndpoint::new(
        "127.0.0.1",
        port,
    ))
    .unwrap();

    let (summary, page) = super::gateway_bounded_session_open_with_client(
        &client,
        "session-page",
        "/workspace/project",
    )
    .await
    .unwrap();
    let requests = server.await.unwrap();

    assert_eq!(summary.message_count, 10_000);
    assert!(page.items.is_empty());
    assert_eq!(requests.len(), 2);
    assert!(
        requests
            .iter()
            .any(|request| request.starts_with("GET /v1/session/session-page/ui/summary?"))
    );
    let page_request = requests
        .iter()
        .find(|request| request.starts_with("GET /v1/session/session-page/ui/messages?"))
        .expect("latest page request");
    assert!(page_request.contains("limit=64"));
    assert!(!requests.iter().any(|request| request.contains("/ui/without-raw")));
}

#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("session_gateway_tests"));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn task_plan_run_stop_gateway_boundary_preserves_task_and_tenant_scope() {
    use {
    vw_api_transport::id::COMPANY_ID_HEADER,
    vw_api_transport::id::PLATFORM_ID_HEADER,
    vw_api_transport::id::TenantScope,
};

    let tenant = TenantScope::new("platform-nested", "company-nested").expect("tenant scope");
    let (client, request) = stop_stub(
        "200 OK",
        r#"{"task_id":"task-nested","status":"cancelled","current_session_id":"task-nested-1"}"#,
        tenant,
    )
    .await;

    let status = super::gateway_task_plan_run_stop_with_client(&client, " task-nested ")
        .await
        .expect("stop response");
    let request = request.await.expect("stop stub should finish");
    let request_lower = request.to_ascii_lowercase();

    assert_eq!(status.task_id, "task-nested");
    assert_eq!(status.status, vw_api_task::TaskPlanRunStatus::Cancelled);
    assert!(request.starts_with("POST /v1/task-plan-run/task-nested/stop HTTP/1.1"));
    assert!(
        request_lower
            .contains(&format!("{}: platform-nested", PLATFORM_ID_HEADER.to_ascii_lowercase()))
    );
    assert!(
        request_lower
            .contains(&format!("{}: company-nested", COMPANY_ID_HEADER.to_ascii_lowercase()))
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn task_plan_run_stop_gateway_boundary_surfaces_unknown_and_cross_tenant_errors() {
    use vw_api_transport::id::TenantScope;

    for (status, body) in [
        ("404 Not Found", r#"{"error":"task-plan-run 不存在"}"#),
        ("403 Forbidden", r#"{"error":"当前租户不可见"}"#),
    ] {
        let tenant = TenantScope::new("platform-nested", "company-nested").expect("tenant scope");
        let (client, request) = stop_stub(status, body, tenant).await;
        let result = super::gateway_task_plan_run_stop_with_client(&client, "task-nested").await;
        request.await.expect("error stop stub should finish");
        assert!(result.is_err(), "{status} must remain an explicit gateway error");
    }

    let unused_listener =
        std::net::TcpListener::bind("127.0.0.1:0").expect("unused stop port should bind");
    let unused_port = unused_listener.local_addr().expect("unused stop address").port();
    drop(unused_listener);
    let client = vw_gateway_client::GatewayClient::new(gateway_endpoint::GatewayEndpoint::new(
        "127.0.0.1",
        unused_port,
    ))
    .expect("unreachable client should build");
    assert!(
        super::gateway_task_plan_run_stop_with_client(&client, "task-request-failure")
            .await
            .is_err()
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn block_on_gateway_runs_future_without_existing_runtime() {
    let result = super::block_on_gateway(async { Ok::<_, String>("completed".to_string()) });

    assert_eq!(result.as_deref(), Ok("completed"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn block_on_gateway_propagates_future_error() {
    let result = super::block_on_gateway(async { Err::<String, _>("gateway failed".to_string()) });

    assert_eq!(result, Err("gateway failed".to_string()));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn gateway_save_session_result_preserves_original_gateway_error() {
    let result = super::gateway_save_session_result_from_future(async {
        Err::<Option<std::path::PathBuf>, _>("original gateway save failure".to_string())
    });

    assert_eq!(result, Err("original gateway save failure".to_string()));
}

#[test]
fn desktop_ui_snapshot_omits_runtime_trajectory() {
    let session = session_ui_types::ChatSession {
        id: "session-1".to_string(),
        title: "Session".to_string(),
        messages: Vec::new(),
        message_ids: Vec::new(),
        calls: vec![serde_json::json!({"tool": "shell"})],
        steps: vec![session_ui_types::ChatSessionStep {
            index: 1,
            turn_id: Some("turn-1".to_string()),
            started_ms: 1,
            finished_ms: Some(2),
            start_snapshot_path: None,
            finish_snapshot_path: None,
            usage: session_ui_types::TokenUsage::default(),
            cost_usd: None,
            finish_reason: Some("stop".to_string()),
            model: Some("provider/model".to_string()),
            tool_timings: Vec::new(),
        }],
        created_ms: 1,
        updated_ms: 2,
    };

    let snapshot = super::session_ui_content_snapshot(&session);

    assert!(snapshot.calls.is_empty());
    assert!(snapshot.steps.is_empty());
    assert_eq!(snapshot.id, session.id);
    assert_eq!(snapshot.updated_ms, session.updated_ms);
}

#[test]
fn gateway_session_message_delta_payload_is_bounded() {
    use session_ui_types::{
        ChatMessage, ChatRole, SessionMessageDelta, SessionMessageRecord,
    };

    let delta = SessionMessageDelta {
        session_id: "session-bounded".to_string(),
        expected_updated_ms: 10,
        updated_ms: 11,
        upserts: vec![SessionMessageRecord {
            seq_no: 10_000,
            message_id: Some("assistant-active".to_string()),
            message: ChatMessage {
                role: ChatRole::Assistant,
                content: "delta".repeat(128),
                model: None,
                think_timing: Vec::new(),
                processing_timing: None,
            },
        }],
        truncate_after: None,
    };
    let bytes = serde_json::to_vec(&delta).unwrap();
    let full_session = session_ui_types::ChatSession {
        id: delta.session_id.clone(),
        title: "baseline".to_string(),
        messages: (0..10_000).map(|_| delta.upserts[0].message.clone()).collect(),
        message_ids: vec![None; 10_000],
        calls: Vec::new(),
        steps: Vec::new(),
        created_ms: 1,
        updated_ms: 11,
    };
    let full_bytes = serde_json::to_vec(&full_session).unwrap().len();

    assert_eq!(delta.upserts.len(), 1);
    assert!(bytes.len() < 1_024, "single-entry payload was {} bytes", bytes.len());
    assert!(full_bytes > bytes.len() * 1_000);
    eprintln!("full_session_bytes={full_bytes} delta_bytes={}", bytes.len());
}

#[test]
fn permanent_session_save_error_only_classifies_payload_too_large() {
    assert!(super::is_permanent_session_save_error(
        "gateway request failed: 413 Payload Too Large"
    ));
    assert!(!super::is_permanent_session_save_error(
        "gateway request failed: 503 Service Unavailable"
    ));
    assert!(!super::is_permanent_session_save_error("database is locked"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn block_on_gateway_runs_future_inside_multithread_runtime() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("multi-thread runtime should build");

    let result = runtime.block_on(async {
        super::block_on_gateway(async { Ok::<_, String>("inside-runtime".to_string()) })
    });

    assert_eq!(result.as_deref(), Ok("inside-runtime"));
}

#[test]
fn desktop_session_persistence_surface_is_gateway_backed() {
    let _ = super::gateway_load_session_async;
    let _ = super::gateway_load_session_any_async;
    let _ = super::gateway_load_sessions_scoped_async;
    let _ = super::gateway_save_session_async;
    let _ = super::gateway_save_agent_session_scoped_async;
    let _ = super::gateway_session_file_path_async;
    let _ = super::gateway_session_todo_list_async;
    let _ = super::gateway_task_plan_run_stop_async;
}

#[test]
fn desktop_gateway_async_surfaces_are_exposed_without_network_access() {
    let _ = super::gateway_load_archived_session_ids_async;
    let _ = super::gateway_session_preview_meta_async;
    let _ = super::gateway_session_step_llm_raw_async;
    let _ = super::gateway_resolve_session_scope_id_async;
    let _ = super::gateway_permission_list_owned_async;
    let _ = super::gateway_set_session_scope_async;
    let _ = super::gateway_current_session_scope_async;
    let _ = super::gateway_question_list_async;
    let _ = super::gateway_question_reply_async;
    let _ = super::gateway_question_reject_async;
    let _ = super::gateway_permission_list_async;
    let _ = super::gateway_permission_reply_async;
    let _ = super::gateway_external_apps_async;
    let _ = super::gateway_external_open_async;
    let _ = super::gateway_external_reveal_async;
    let _ = super::gateway_skills_async;
    let _ = super::gateway_skill_detail_async;
    let _ = super::gateway_skill_create_async;
    let _ = super::gateway_skill_install_builtin_async;
    let _ = super::gateway_skill_set_enabled_async;
    let _ = super::gateway_skill_delete_async;
    let _ = super::gateway_plugins_async;
    let _ = super::gateway_plugin_set_enabled_async;
    let _ = super::gateway_plugin_delete_async;
    let _ = super::gateway_project_change_records_async;
    let _ = super::gateway_skill_market_sources_async;
    let _ = super::gateway_skill_market_recommended_async;
    let _ = super::gateway_skill_market_skills_async;
    let _ = super::gateway_skill_market_categories_async;
    let _ = super::gateway_skill_market_skill_detail_async;
    let _ = super::gateway_skill_market_skill_file_async;
    let _ = super::gateway_skill_market_skill_sets_async;
    let _ = super::gateway_skill_market_skill_set_detail_async;
    let _ = super::gateway_shiju_account_login_async;
    let _ = super::gateway_shiju_account_login_poll_async;
    let _ = super::gateway_shiju_account_profile_async;
    let _ = super::gateway_shiju_app_catalog_async;
    let _ = super::gateway_shiju_apps_async;
    let _ = super::gateway_shiju_app_api_key_binding_async;
    let _ = super::gateway_shiju_app_api_keys_async;
    let _ = super::gateway_shiju_app_save_api_key_binding_async;
    let _ = super::gateway_shiju_app_prepare_launch_async;
    let _ = super::gateway_shiju_skill_search_async;
    let _ = super::gateway_shiju_skill_installed_async;
    let _ = super::gateway_shiju_system_skills_async;
    let _ = super::gateway_shiju_maintained_skills_async;
    let _ = super::gateway_shiju_skill_tags_async;
    let _ = super::gateway_shiju_tenant_skill_tags_async;
    let _ = super::gateway_shiju_skill_detail_async;
    let _ = super::gateway_shiju_skill_readme_async;
    let _ = super::gateway_shiju_skill_versions_async;
    let _ = super::gateway_shiju_skill_remote_install_async;
    let _ = super::gateway_shiju_skill_remote_uninstall_async;
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn desktop_gateway_blocking_surfaces_are_exposed_without_invoking_gateway() {
    let _ = super::gateway_load_session;
    let _ = super::gateway_load_session_any;
    let _ = super::gateway_load_sessions_scoped;
    let _ = super::gateway_load_archived_session_ids;
    let _ = super::gateway_session_preview_meta;
    let _ = super::gateway_session_file_path;
    let _ = super::gateway_resolve_session_scope_id;
    let _ = super::gateway_save_session_result;
    let _ = super::gateway_save_session;
    let _ = super::gateway_set_session_scope;
    let _ = super::gateway_current_session_scope;
    let _ = super::gateway_question_list;
    let _ = super::gateway_question_reply;
    let _ = super::gateway_question_reject;
    let _ = super::gateway_permission_list;
    let _ = super::gateway_permission_reply;
    let _ = super::gateway_save_agent_session_scoped;
    let _ = super::gateway_project_change_records;
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn session_message_delta_refreshes_count_for_conflict_and_gap() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    for status in ["409 Conflict", "400 Bad Request"] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let mut requests = Vec::new();
            for index in 0..2 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut bytes = Vec::new();
                let mut buffer = [0_u8; 4096];
                loop {
                    let read = stream.read(&mut buffer).await.unwrap();
                    bytes.extend_from_slice(&buffer[..read]);
                    if read == 0 || bytes.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                requests.push(String::from_utf8(bytes).unwrap());
                let (status, body) = if index == 0 {
                    (status, r#"{"error":"session message delta would create a seq_no gap at 2"}"#)
                } else {
                    (
                        "200 OK",
                        r#"{"id":"s1","title":"Session","updated_ms":42,"message_count":2,"call_count":0}"#,
                    )
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).await.unwrap();
            }
            requests
        });
        let client = vw_gateway_client::GatewayClient::new(
            gateway_endpoint::GatewayEndpoint::new("127.0.0.1", port),
        )
        .unwrap();
        let delta = session_ui_types::SessionMessageDelta {
            session_id: "s1".into(),
            expected_updated_ms: 10,
            updated_ms: 11,
            upserts: Vec::new(),
            truncate_after: None,
        };
        let result =
            super::gateway_session_message_delta_with_client(&client, "s1", Some("/repo"), &delta)
                .await;
        assert_eq!(
            result,
            Err(super::SessionMessageDeltaSaveError::Stale {
                stored_updated_ms: 42,
                stored_message_count: 2,
            })
        );
        let requests = server.await.unwrap();
        assert!(requests[0].starts_with("PATCH /v1/session/s1/ui/messages"));
        assert!(requests[1].starts_with("GET /v1/session/s1/ui/summary"));
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn session_message_delta_rejects_invalid_requests_and_keeps_outages_retryable() {
    use vw_api_transport::id::TenantScope;
    for (status, permanent) in [
        ("400 Bad Request", true),
        ("403 Forbidden", true),
        ("413 Payload Too Large", true),
        ("503 Service Unavailable", false),
    ] {
        let (client, request) = stop_stub(
            status,
            r#"{"error":"request failed"}"#,
            TenantScope::new("platform-test", "company-test").unwrap(),
        )
        .await;
        let delta = session_ui_types::SessionMessageDelta {
            session_id: "s1".into(),
            expected_updated_ms: 10,
            updated_ms: 11,
            upserts: Vec::new(),
            truncate_after: None,
        };
        let result =
            super::gateway_session_message_delta_with_client(&client, "s1", Some("/repo"), &delta)
                .await;
        request.await.unwrap();
        if permanent {
            assert!(matches!(result, Err(super::SessionMessageDeltaSaveError::Rejected(_))));
        } else {
            assert!(matches!(result, Err(super::SessionMessageDeltaSaveError::Other(_))));
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn session_history_conflict_does_not_rebase_and_retry_wrong_rows() {
    use vw_api_transport::id::TenantScope;
    let (client, request) = stop_stub(
        "409 Conflict",
        r#"{"error":"session history conflict at seq_no 0"}"#,
        TenantScope::new("platform-test", "company-test").unwrap(),
    )
    .await;
    let delta = session_ui_types::SessionMessageDelta {
        session_id: "s1".into(),
        expected_updated_ms: 10,
        updated_ms: 11,
        upserts: vec![],
        truncate_after: None,
    };
    let result =
        super::gateway_session_message_delta_with_client(&client, "s1", Some("/repo"), &delta)
            .await;
    assert!(matches!(result, Err(super::SessionMessageDeltaSaveError::HistoryConflict(_))));
    request.await.unwrap();
}

#[cfg(not(target_arch = "wasm32"))]
mod change_request_identity {
    use super::stop_stub;
    use crate::session_gateway::changes::*;
    use vw_api_transport::TenantScope;

    fn context() -> ChangeContext {
        ChangeContext {
            session_id: "s".into(),
            directory: Some("/p".into()),
            user_generation: 1,
            open_generation: 2,
        }
    }

    const SUMMARY: &str = r#"{"sessionID":"s","scope":{"kind":"turn","messageID":"u"},"revision":3,"coverage":"complete","files":[{"fileID":"f","path":"a","status":"modified","detail_available":true}]}"#;
    const EMPTY: &str = r#"{"sessionID":"s","scope":{"kind":"turn","messageID":"u"},"revision":4,"coverage":"complete","files":[]}"#;
    const DETAIL: &str = r#"{"sessionID":"s","scope":{"kind":"turn","messageID":"u"},"revision":3,"coverage":"complete","files":[{"fileID":"f","path":"a","status":"modified","detail_available":true,"unified_diff":"+a"}]}"#;

    async fn fetch(request: ChangeRequest, body: &'static str) -> ChangeReply {
        let (client, wire) =
            stop_stub("200 OK", body, TenantScope::new("platform-test", "company-test").unwrap())
                .await;
        let reply = request.fetch(&client).await;
        let http = wire.await.unwrap();
        assert!(http.starts_with("GET /v1/session/s/changes/"));
        assert!(http.contains("directory=%2Fp"));
        assert!(http.contains("messageID=u"));
        if body == DETAIL {
            assert!(http.contains("/details?") && http.contains("fileID="));
        } else {
            assert!(http.contains("/summary?") && !http.contains("fileID="));
        }
        reply
    }

    #[tokio::test]
    async fn turn_change_card_hover_does_not_replace_panel_or_survive_refresh() {
        let mut state = SessionChanges::default();
        let ctx = context();
        let first = state.request_summary(&ctx, Some("u")).unwrap();
        assert!(state.apply(&ctx, fetch(first, SUMMARY).await));
        let panel = state.details(&ctx, Some("u"), Some("f")).unwrap();
        let hover = state.request_preview(&ctx, "u", "f").unwrap();
        assert!(state.request_preview(&ctx, "u", "f").is_none());
        assert!(state.apply(&ctx, fetch(hover, DETAIL).await));
        assert!(matches!(state.preview(&ctx, "u", "f"), Some(Load::Ready(_))));
        assert!(state.apply(&ctx, fetch(panel, DETAIL).await));
        let _ = state.request_summary(&ctx, Some("u"));
        assert!(state.preview(&ctx, "u", "f").is_none());
    }

    #[tokio::test]
    async fn reconnect_and_replay_cannot_revive_empty_turn() {
        let mut state = SessionChanges::default();
        let ctx = context();
        let first = state.history(&ctx, ["u"], false).pop().unwrap();
        assert!(state.history(&ctx, ["u"], false).is_empty());
        assert!(state.apply(&ctx, fetch(first, SUMMARY).await));
        let detail = state.details(&ctx, Some("u"), Some("f")).unwrap();
        assert!(state.apply(&ctx, fetch(detail, DETAIL).await));
        assert!(matches!(state.detail(&ctx, Some("u"), Some("f")), Some(Load::Ready(_))));
        let pending = state.history(&ctx, ["u"], true).pop().unwrap();
        let latest = state.history(&ctx, ["u"], true).pop().unwrap();
        let reply = fetch(latest, EMPTY).await;
        assert!(state.apply(&ctx, reply.clone()));
        assert!(!state.apply(&ctx, reply));
        assert!(!state.apply(&ctx, fetch(pending, SUMMARY).await));
        assert!(
            matches!(state.summary(&ctx, Some("u")), Some(Load::Ready(s)) if s.files.is_empty())
        );
        assert!(state.detail(&ctx, Some("u"), Some("f")).is_none());
    }

    #[tokio::test]
    async fn switched_context_timeout_and_wrong_file() {
        let ctx = context();
        let mut state = SessionChanges::default();
        let request = state.history(&ctx, ["u"], false).pop().unwrap();
        let reply = fetch(request.clone(), SUMMARY).await;
        for other in [
            ChangeContext { session_id: "other".into(), ..ctx.clone() },
            ChangeContext { directory: Some("/other".into()), ..ctx.clone() },
            ChangeContext { open_generation: 3, ..ctx.clone() },
            ChangeContext { user_generation: 2, ..ctx.clone() },
        ] {
            assert!(!state.apply(&other, reply.clone()));
            assert!(state.summary(&other, Some("u")).is_none());
        }
        let (client, wire) = stop_stub(
            "504 Gateway Timeout",
            r#"{"error":"timeout"}"#,
            TenantScope::new("platform-test", "company-test").unwrap(),
        )
        .await;
        assert!(state.apply(&ctx, request.fetch(&client).await));
        wire.await.unwrap();
        assert!(matches!(state.summary(&ctx, Some("u")), Some(Load::Failed)));
        assert!(!state.apply(&ctx, reply));
        let wrong = state.details(&ctx, Some("u"), Some("other")).unwrap();
        assert!(state.apply(&ctx, fetch(wrong, DETAIL).await));
        assert!(matches!(state.detail(&ctx, Some("u"), Some("other")), Some(Load::Failed)));
    }

    #[tokio::test]
    async fn notification_rejects_stale_revision_and_wrong_scope() {
        let ctx = context();
        let mut state = SessionChanges::default();
        use crate::agent_stream::session_change_message;
        use crate::agent_stream_events::StreamMessage;
        let payload: serde_json::Value = serde_json::from_str(
            r#"{"type":"chat.session_change_updated","sessionID":"s","messageID":"u","revision":4}"#,
        ).unwrap();
        assert!(session_change_message(7, "other", payload.clone()).is_none());
        let Some(StreamMessage::AgentChangesUpdated(7, event)) =
            session_change_message(7, "s", payload)
        else { panic!("missing scoped update") };
        let request = state.updated(&ctx, &event).pop().unwrap();
        assert!(state.updated(&ctx, &event).is_empty());
        assert!(state.apply(&ctx, fetch(request, SUMMARY).await));
        assert!(matches!(state.summary(&ctx, Some("u")), Some(Load::Failed)));
        let retry = state.history(&ctx, ["u"], true).pop().unwrap();
        let wrong = r#"{"sessionID":"s","scope":{"kind":"session"},"revision":5,"coverage":"complete","files":[]}"#;
        assert!(state.apply(&ctx, fetch(retry, wrong).await));
        assert!(matches!(state.summary(&ctx, Some("u")), Some(Load::Failed)));
    }

    #[tokio::test]
    async fn session_net_and_turn_have_independent_revisions_and_requests() {
        let mut state = SessionChanges::default();
        let ctx = context();
        assert!(state.request_summary(&ctx, Some(" ")).is_none());
        let session = state.request_summary(&ctx, None).unwrap();
        let (client, wire) = stop_stub("200 OK",
            r#"{"sessionID":"s","scope":{"kind":"session"},"revision":2,"coverage":"complete","files":[]}"#,
            TenantScope::new("platform-test", "company-test").unwrap()).await;
        assert!(state.apply(&ctx, session.fetch(&client).await));
        assert!(!wire.await.unwrap().contains("messageID"));
        let event =
            serde_json::from_str(r#"{"sessionID":"s","messageID":"u","revision":3}"#).unwrap();
        let mut pending = state.updated(&ctx, &event);
        assert_eq!(pending.len(), 2);
        assert!(state.apply(&ctx, fetch(pending.remove(0), SUMMARY).await));
        assert!(matches!(state.summary(&ctx, None), Some(Load::Loading)));
        assert!(
            matches!(state.summary(&ctx, Some("u")), Some(Load::Ready(s)) if s.files.len() == 1)
        );
        let old = state.details(&ctx, Some("u"), Some("f")).unwrap();
        let _new = state.details(&ctx, Some("u"), Some("g")).unwrap();
        assert!(!state.apply(&ctx, fetch(old, DETAIL).await));
        assert!(state.detail(&ctx, Some("u"), Some("f")).is_none());
    }
}

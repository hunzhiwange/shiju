// 覆盖 UI 会话快照、原始模型步骤及归档作用域持久化。

use super::*;
use crate::ui_ops::*;
use axum::Json;
use session_ui_types as ui_models;
use vw_api_todo::todo::{TodoPriority, TodoStatus};
use std::collections::BTreeSet;
use gateway_instance::host::InstanceQuery;
use session_store::ui_store;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, HeaderValue};
use rusqlite::{Connection, params};
use std::path::Path as FsPath;
use std::sync::Once;
use tempfile::TempDir;
use vw_api_session::session::{
    GatewaySessionMessagePageQuery, GatewaySessionScopeBody, GatewaySessionTodoItem, GatewaySessionTodoPutBody,
};
use session_info::{Info as AgentSessionInfo, TimeInfo as AgentSessionTimeInfo};

static TEST_HOME: Once = Once::new();
static UI_OPS_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn ensure_test_home() {
    TEST_HOME.call_once(|| {
        let dir = ui_ops_test_home();
        std::fs::create_dir_all(&dir).expect("test home should be created");
        unsafe {
            std::env::set_var("VIBEWINDOW_TEST_HOME", dir);
        }
    });
}

fn ui_ops_test_home() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("vw-ui-ops-tests-{}", std::process::id()))
}

fn query_for(directory: &FsPath) -> InstanceQuery {
    InstanceQuery { directory: Some(directory.to_string_lossy().to_string()) }
}

fn headers_for(directory: &FsPath) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        "x-directory",
        HeaderValue::from_str(&directory.to_string_lossy()).expect("valid directory header"),
    );
    headers
}

fn session(id: &str, title: &str) -> ui_models::ChatSession {
    scoped_session(id, title, "hello", 20)
}

fn pending_raw_artifact(
    session_id: &str,
    turn_id: &str,
    step_index: u32,
) -> session_port::llm_raw::LlmRawArtifact {
    pending_raw_artifact_with_output(session_id, turn_id, step_index, "answer")
}

fn pending_raw_artifact_with_output(
    session_id: &str,
    turn_id: &str,
    step_index: u32,
    output: &str,
) -> session_port::llm_raw::LlmRawArtifact {
    session_port::llm_raw::LlmRawArtifact::from_full_raw_rounds(
        turn_id,
        &[serde_json::json!({
            "session_id": session_id,
            "step_index": step_index,
            "model": "provider/model",
            "system": ["system"],
            "messages": [{"role": "user", "content": "hello"}],
            "message_sources": [null],
            "request": {"config": {"model": "provider/model"}, "tools": []},
            "output": {"text": output}
        })],
    )
    .expect("valid pending raw artifact")
}

#[tokio::test(flavor = "multi_thread")]
// 原始模型产物由轮次和步骤共同标识，单独使用步骤序号会覆盖不同轮次的数据。
async fn llm_raw_endpoint_distinguishes_turns_with_same_step_index() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);

    let project = TempDir::new().expect("project dir");
    let project_path = project.path();
    let session_id = "same-step-two-turns";
    let scope = ui_store::resolve_session_scope_id(Some(&project_path.to_string_lossy()), None)
        .expect("project directory should resolve to a scope");
    let tenant = ui_store::current_tenant_scope();
    let mut body = scoped_session(session_id, "Two turns", "hello", 20);
    body.steps = [("turn-a", 1_u64, "first"), ("turn-b", 3_u64, "second")]
        .into_iter()
        .map(|(turn_id, started_ms, _)| ui_models::ChatSessionStep {
            index: 1,
            turn_id: Some(turn_id.to_string()),
            started_ms,
            finished_ms: Some(started_ms + 1),
            start_snapshot_path: None,
            finish_snapshot_path: None,
            usage: ui_models::TokenUsage::default(),
            cost_usd: None,
            finish_reason: Some("stop".to_string()),
            model: Some("test-model".to_string()),
            tool_timings: Vec::new(),
        })
        .collect();
    let raw_artifacts = [("turn-a", "first"), ("turn-b", "second")]
        .into_iter()
        .map(|(turn_id, output)| pending_raw_artifact_with_output(session_id, turn_id, 1, output))
        .collect::<Vec<_>>();
    let expected_steps = body
        .steps
        .iter()
        .map(|step| {
            session_store::store::LlmRawStepKey::new(
                step.turn_id.clone().expect("turn id"),
                step.index,
            )
            .expect("valid raw step key")
        })
        .collect::<Vec<_>>();
    ui_store::commit_session_ui_snapshot_scoped_for_tenant(
        &tenant,
        &body,
        Some(&scope),
        &raw_artifacts,
        &expected_steps,
    )
    .expect("runtime trajectory should commit");

    let Json(first) = session_step_llm_raw_get::<Host>(
        Path((session_id.to_string(), "turn-a".to_string(), 1)),
        Query(query_for(project_path)),
        HeaderMap::new(),
    )
    .await
    .expect("first turn raw");
    let Json(second) = session_step_llm_raw_get::<Host>(
        Path((session_id.to_string(), "turn-b".to_string(), 1)),
        Query(query_for(project_path)),
        HeaderMap::new(),
    )
    .await
    .expect("second turn raw");

    assert_eq!(
        first.as_ref().and_then(|raw| raw.pointer("/output/text")),
        Some(&serde_json::json!("first"))
    );
    assert_eq!(
        second.as_ref().and_then(|raw| raw.pointer("/output/text")),
        Some(&serde_json::json!("second"))
    );
    assert_ne!(first, second);
}

fn scoped_session(id: &str, title: &str, content: &str, updated_ms: u64) -> ui_models::ChatSession {
    ui_models::ChatSession {
        id: id.to_string(),
        title: title.to_string(),
        messages: vec![ui_models::ChatMessage {
            role: ui_models::ChatRole::User,
            content: content.to_string(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        }],
        message_ids: vec![Some("message-1".to_string())],
        calls: vec![serde_json::json!({"tool": "noop"})],
        steps: vec![ui_models::ChatSessionStep {
            index: 0,
            turn_id: None,
            started_ms: 1,
            finished_ms: Some(2),
            start_snapshot_path: None,
            finish_snapshot_path: None,
            usage: ui_models::TokenUsage {
                input_tokens: 3,
                output_tokens: 5,
                cached_tokens: 0,
                reasoning_tokens: 1,
            },
            cost_usd: Some(0.01),
            finish_reason: Some("stop".to_string()),
            model: Some("test-model".to_string()),
            tool_timings: Vec::new(),
        }],
        created_ms: 10,
        updated_ms,
    }
}

fn save_runtime_session(project_path: &FsPath, session: &ui_models::ChatSession) -> String {
    let tenant = ui_store::current_tenant_scope();
    let scope = ui_store::resolve_session_scope_id_for_tenant(
        &tenant,
        Some(&project_path.to_string_lossy()),
        None,
    )
    .expect("project directory should resolve to a scope");
    ui_store::save_session_scoped_for_tenant(&tenant, session, Some(&scope))
        .expect("runtime session should save");
    scope
}

#[tokio::test(flavor = "multi_thread")]
async fn session_ui_summary_omits_message_payload() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    let project = TempDir::new().unwrap();
    let body = scoped_session("bounded-summary", "Summary", "secret-body", 20);
    save_runtime_session(project.path(), &body);
    let Json(summary) = session_ui_summary::<Host>(
        Path(body.id.clone()),
        Query(query_for(project.path())),
        HeaderMap::new(),
    )
    .await
    .unwrap();
    let encoded = serde_json::to_value(summary).unwrap();
    assert_eq!(encoded["message_count"], 1);
    assert!(encoded.get("messages").is_none());
    assert!(encoded.get("calls").is_none());
    assert!(encoded.get("steps").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn session_ui_summary_refreshes_a_stale_delta_before_first_response() {
    let _env = super::env_lock().lock().await;
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    let project = TempDir::new().unwrap();
    let body = scoped_session("pending-stale-delta", "Draft", "first message", 20);
    let session_id = body.id.clone();
    let query = || Query(query_for(project.path()));
    let Json(saved) =
        session_ui_save::<Host>(Path(session_id.clone()), query(), HeaderMap::new(), Json(body))
            .await
            .unwrap();
    assert!(saved);

    let mut delta = ui_models::SessionMessageDelta {
        session_id: session_id.clone(),
        expected_updated_ms: 19,
        updated_ms: 21,
        upserts: vec![ui_models::SessionMessageRecord {
            seq_no: 1,
            message_id: Some("pending-assistant".to_owned()),
            message: ui_models::ChatMessage {
                role: ui_models::ChatRole::Assistant,
                content: "partial answer".to_owned(),
                model: None,
                think_timing: Vec::new(),
                processing_timing: None,
            },
        }],
        truncate_after: None,
    };
    let error = session_ui_message_delta::<Host>(
        Path(session_id.clone()),
        query(),
        HeaderMap::new(),
        Json(delta.clone()),
    )
    .await
    .expect_err("the initial write must have advanced the session version");
    assert_eq!(error.status, axum::http::StatusCode::CONFLICT);

    let Json(summary) =
        session_ui_summary::<Host>(Path(session_id.clone()), query(), HeaderMap::new()).await.unwrap();
    assert_eq!(summary.updated_ms, 20);
    assert_eq!(summary.message_count, 1);
    assert_eq!(summary.last_content.as_deref(), Some("first message"));
    delta.expected_updated_ms = summary.updated_ms;
    let Json(retry) =
        session_ui_message_delta::<Host>(Path(session_id.clone()), query(), HeaderMap::new(), Json(delta))
            .await
            .unwrap();
    assert_eq!(retry.upserted_rows, 1);

    let Json(page) = session_ui_messages::<Host>(
        Path(session_id.clone()),
        Query(GatewaySessionMessagePageQuery {
            directory: Some(project.path().to_string_lossy().into_owned()),
            cursor: None,
            limit: None,
            direction: Default::default(),
        }),
        HeaderMap::new(),
    )
    .await
    .unwrap();
    assert_eq!(page.total_count, 2);
    assert_eq!(page.items[1].message.content, "partial answer");
    let Json(preview) =
        session_ui_preview_meta::<Host>(Path(session_id.clone()), query(), HeaderMap::new()).await.unwrap();
    assert!(preview.is_some(), "pending root remains discoverable");
    let scope = ui_store::resolve_session_scope_id(
        Some(&project.path().to_string_lossy()), None,
    ).unwrap();
    assert!(!ui_store::has_committed_first_response(
        &ui_store::current_tenant_scope(), &scope, &session_id,
    ).unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn session_ui_messages_enforces_page_limit() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    let project = TempDir::new().unwrap();
    let mut body = scoped_session("bounded-page", "Page", "0", 20);
    body.messages = (0..10_000)
        .map(|index| ui_models::ChatMessage {
            role: ui_models::ChatRole::User,
            content: index.to_string(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        })
        .collect();
    body.message_ids = (0..10_000).map(|index| Some(format!("m-{index}"))).collect();
    save_runtime_session(project.path(), &body);
    let Json(page) = session_ui_messages::<Host>(
        Path(body.id),
        Query(GatewaySessionMessagePageQuery {
            directory: Some(project.path().to_string_lossy().into_owned()),
            cursor: None,
            limit: None,
            direction: Default::default(),
        }),
        HeaderMap::new(),
    )
    .await
    .unwrap();
    assert_eq!(page.items.len(), 64);
    assert_eq!(page.total_count, 10_000);
    assert!(page.next_cursor.is_some());
    assert!(serde_json::to_vec(&page).unwrap().len() < 32_000);
}

#[tokio::test(flavor = "multi_thread")]
async fn session_ui_messages_rejects_foreign_cursor() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    let project = TempDir::new().unwrap();
    let body = scoped_session("cursor-owner", "Page", "0", 20);
    let scope = save_runtime_session(project.path(), &body);
    let tenant = ui_store::current_tenant_scope();
    let cursor: String = serde_json::to_vec(&serde_json::json!({
        "session_id": "another-session",
        "platform_id": tenant.platform_id().as_ref(),
        "company_id": tenant.company_id().as_ref(),
        "scope": scope,
        "before_seq_no": 1,
    }))
    .unwrap().iter().map(|byte| format!("{byte:02x}")).collect();
    let error = session_ui_messages::<Host>(
        Path(body.id),
        Query(GatewaySessionMessagePageQuery {
            directory: Some(project.path().to_string_lossy().into_owned()),
            cursor: Some(cursor),
            limit: Some(1),
            direction: Default::default(),
        }),
        HeaderMap::new(),
    )
    .await
    .expect_err("foreign cursor must fail");
    assert!(error.to_string().contains("does not match request scope"));
}

#[tokio::test(flavor = "multi_thread")]
async fn session_ui_message_delta_rejects_invalid_and_missing_targets() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    let project = TempDir::new().unwrap();
    let body = scoped_session("invalid-delta", "Delta", "0", 20);
    save_runtime_session(project.path(), &body);
    for (id, updated_ms, expected_status) in [
        (body.id.as_str(), 19, axum::http::StatusCode::BAD_REQUEST),
        ("missing-delta", 21, axum::http::StatusCode::NOT_FOUND),
    ] {
        let error = session_ui_message_delta::<Host>(
            Path(id.to_string()),
            Query(query_for(project.path())),
            HeaderMap::new(),
            Json(ui_models::SessionMessageDelta {
                session_id: id.to_string(),
                expected_updated_ms: 20,
                updated_ms,
                upserts: Vec::new(),
                truncate_after: None,
            }),
        )
        .await
        .expect_err("invalid delta must fail");
        assert_eq!(error.status, expected_status);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn session_ui_message_delta_rejects_stale_version() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    let project = TempDir::new().unwrap();
    let body = scoped_session("stale-delta", "Delta", "0", 20);
    save_runtime_session(project.path(), &body);
    let error = session_ui_message_delta::<Host>(
        Path(body.id.clone()),
        Query(query_for(project.path())),
        HeaderMap::new(),
        Json(ui_models::SessionMessageDelta {
            session_id: body.id,
            expected_updated_ms: 19,
            updated_ms: 21,
            upserts: Vec::new(),
            truncate_after: None,
        }),
    )
    .await
    .expect_err("stale delta must fail");
    assert_eq!(error.status, axum::http::StatusCode::CONFLICT);
}

pub(super) fn agent_session(id: &str, project_id: &str, title: &str, updated: u64) -> AgentSessionInfo {
    AgentSessionInfo {
        id: id.to_string(),
        slug: format!("slug-{project_id}"),
        project_id: project_id.to_string(),
        directory: format!("/work/{project_id}"),
        parent_id: None,
        summary: None,
        share: None,
        title: title.to_string(),
        version: "test".to_string(),
        time: AgentSessionTimeInfo {
            created: updated.saturating_sub(1),
            updated,
            compacting: None,
            archived: None,
        },
        permission: None,
        fork_execution_started: None,
        revert: None,
    }
}

fn old_project_database_path(scope: &str) -> std::path::PathBuf {
    config_runtime_paths::home_config_dir(&agent_paths::paths().home)
        .join("storage/session/scoped")
        .join(session_paths::session_scope_key(scope))
        .join("index.sqlite3")
}

// 运行时存储与 UI 快照使用独立夹具，避免保存界面状态时重复提交原始模型产物。
#[test]
fn ui_handlers_are_available() {
    let _ = session_ui_get::<Host>;
    let _ = session_ui_save::<Host>;
    let _ = session_ui_previews::<Host>;
    let _ = session_ui_preview_meta::<Host>;
    let _ = session_archived_get::<Host>;
    let _ = session_archived_put::<Host>;
    let _ = session_path_get::<Host>;
    let _ = session_scope_get::<Host>;
    let _ = session_scope_put::<Host>;
    let _ = session_ui_get_any::<Host>;
    let _ = session_step_llm_raw_get::<Host>;
}

#[tokio::test(flavor = "multi_thread")]
// 错误用例固定失败发生在持久化之前，避免跨会话或跨作用域修改已有数据。
async fn session_step_llm_raw_get_returns_requested_step_and_null_for_missing() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);

    let project = TempDir::new().expect("project dir");
    let project_path = project.path();
    let mut body = scoped_session("single-step-raw", "Single step", "hello", 20);
    body.steps[0].index = 7;
    let mut step_eight = body.steps[0].clone();
    step_eight.index = 8;
    body.steps.push(step_eight);
    save_runtime_session(project_path, &body);
    let Json(saved) = session_ui_save::<Host>(
        Path(body.id.clone()),
        Query(query_for(project_path)),
        HeaderMap::new(),
        Json(body.clone()),
    )
    .await
    .expect("session should save");
    assert!(saved);
    let scope = ui_store::resolve_session_scope_id(Some(&project_path.to_string_lossy()), None)
        .expect("project directory should resolve to a scope");
    ui_store::persist_llm_raw_step(&body.id, 7, &serde_json::json!({"step": 7}), Some(&scope))
        .expect("step 7 raw payload should persist");
    ui_store::persist_llm_raw_step(&body.id, 8, &serde_json::json!({"step": 8}), Some(&scope))
        .expect("step 8 raw payload should persist");

    let Json(with_raw_indices) =
        session_ui_get::<Host>(Path(body.id.clone()), Query(query_for(project_path)), HeaderMap::new())
            .await
            .expect("session UI should load raw step indices");
    assert_eq!(
        with_raw_indices.expect("session exists").llm_raw_step_indices,
        BTreeSet::from([7, 8])
    );

    let Json(found) = session_step_llm_raw_get::<Host>(
        Path((body.id.clone(), "legacy".to_string(), 7)),
        Query(query_for(project_path)),
        HeaderMap::new(),
    )
    .await
    .expect("requested raw payload should load");
    let Json(found_with_blank_turn) = session_step_llm_raw_get::<Host>(
        Path((body.id.clone(), "  ".to_string(), 7)),
        Query(query_for(project_path)),
        HeaderMap::new(),
    )
    .await
    .expect("blank turn id should use legacy lookup");
    let Json(found_with_legacy_cache_key) = session_step_llm_raw_get::<Host>(
        Path((body.id.clone(), "legacy-step-7".to_string(), 7)),
        Query(query_for(project_path)),
        HeaderMap::new(),
    )
    .await
    .expect("legacy cache key should use legacy lookup");
    let Json(missing) = session_step_llm_raw_get::<Host>(
        Path((body.id, "legacy".to_string(), 9)),
        Query(query_for(project_path)),
        HeaderMap::new(),
    )
    .await
    .expect("missing raw payload should return null");

    assert_eq!(found, Some(serde_json::json!({"step": 7})));
    assert_eq!(found_with_blank_turn, found);
    assert_eq!(found_with_legacy_cache_key, found);
    assert_eq!(missing, None);
}

#[tokio::test(flavor = "multi_thread")]
// 原始产物查询同时受项目和租户约束，已知标识也不能绕过作用域检查。
async fn session_step_llm_raw_get_isolates_project_scope() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);

    let project_a = TempDir::new().expect("project A dir");
    let project_b = TempDir::new().expect("project B dir");
    let session_id = "scope-isolated-raw";
    for (project, value) in [(&project_a, "project-a"), (&project_b, "project-b")] {
        let mut body = scoped_session(session_id, value, value, 20);
        body.steps[0].index = 3;
        save_runtime_session(project.path(), &body);
        let Json(saved) = session_ui_save::<Host>(
            Path(body.id.clone()),
            Query(query_for(project.path())),
            HeaderMap::new(),
            Json(body),
        )
        .await
        .expect("scoped session should save");
        assert!(saved);
        let scope =
            ui_store::resolve_session_scope_id(Some(&project.path().to_string_lossy()), None)
                .expect("project directory should resolve to a scope");
        ui_store::persist_llm_raw_step(
            session_id,
            3,
            &serde_json::json!({"project": value}),
            Some(&scope),
        )
        .expect("scoped raw payload should persist");
    }

    let Json(raw_a) = session_step_llm_raw_get::<Host>(
        Path((session_id.to_string(), "legacy".to_string(), 3)),
        Query(query_for(project_a.path())),
        HeaderMap::new(),
    )
    .await
    .expect("project A raw payload should load");
    let Json(raw_b) = session_step_llm_raw_get::<Host>(
        Path((session_id.to_string(), "legacy".to_string(), 3)),
        Query(query_for(project_b.path())),
        HeaderMap::new(),
    )
    .await
    .expect("project B raw payload should load");

    assert_eq!(raw_a, Some(serde_json::json!({"project": "project-a"})));
    assert_eq!(raw_b, Some(serde_json::json!({"project": "project-b"})));
}

#[tokio::test(flavor = "multi_thread")]
async fn session_step_llm_raw_get_isolates_tenants() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);

    let project = TempDir::new().expect("shared project dir");
    let session_id = "tenant-isolated-raw";
    let tenant_a =
        vw_api_transport::TenantScope::new("platform-raw-a", "company-raw-a").expect("tenant A");
    let tenant_b =
        vw_api_transport::TenantScope::new("platform-raw-b", "company-raw-b").expect("tenant B");

    for (tenant, value) in [(tenant_a.clone(), "tenant-a"), (tenant_b.clone(), "tenant-b")] {
        ui_store::with_tenant_scope(tenant.clone(), async {
            let mut body = scoped_session(session_id, value, value, 20);
            body.steps[0].index = 4;
            save_runtime_session(project.path(), &body);
            let Json(saved) = session_ui_save::<Host>(
                Path(body.id.clone()),
                Query(query_for(project.path())),
                HeaderMap::new(),
                Json(body),
            )
            .await
            .expect("tenant session should save");
            assert!(saved);
            let scope = ui_store::resolve_session_scope_id_for_tenant(
                &tenant,
                Some(&project.path().to_string_lossy()),
                None,
            )
            .expect("tenant project scope should resolve");
            ui_store::persist_llm_raw_step(
                session_id,
                4,
                &serde_json::json!({"tenant": value}),
                Some(&scope),
            )
            .expect("tenant raw payload should persist");
        })
        .await;
    }

    let raw_a = ui_store::with_tenant_scope(
        tenant_a,
        session_step_llm_raw_get::<Host>(
            Path((session_id.to_string(), "legacy".to_string(), 4)),
            Query(query_for(project.path())),
            HeaderMap::new(),
        ),
    )
    .await
    .expect("tenant A raw payload should load")
    .0;
    let raw_b = ui_store::with_tenant_scope(
        tenant_b,
        session_step_llm_raw_get::<Host>(
            Path((session_id.to_string(), "legacy".to_string(), 4)),
            Query(query_for(project.path())),
            HeaderMap::new(),
        ),
    )
    .await
    .expect("tenant B raw payload should load")
    .0;

    assert_eq!(raw_a, Some(serde_json::json!({"tenant": "tenant-a"})));
    assert_eq!(raw_b, Some(serde_json::json!({"tenant": "tenant-b"})));
}

#[tokio::test(flavor = "multi_thread")]
async fn session_step_llm_raw_get_maps_storage_error_to_internal_error() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);

    let project = TempDir::new().expect("project dir");
    let project_path = project.path();
    let scope = ui_store::resolve_session_scope_id(Some(&project_path.to_string_lossy()), None)
        .expect("project directory should resolve to a scope");
    let session_id = format!("invalid-single-step-raw-{}", std::process::id());
    let mut body = scoped_session(&session_id, "Invalid JSON", "hello", 20);
    body.steps[0].index = 7;
    save_runtime_session(project_path, &body);
    let Json(saved) = session_ui_save::<Host>(
        Path(session_id.clone()),
        Query(query_for(project_path)),
        HeaderMap::new(),
        Json(body),
    )
    .await
    .expect("session should save");
    assert!(saved);
    ui_store::persist_llm_raw_step(
        &session_id,
        7,
        &serde_json::json!({"valid": true}),
        Some(&scope),
    )
    .expect("raw payload should persist before injection");
    let tenant = ui_store::current_tenant_scope();
    let connection =
        Connection::open(ui_store::session_file_path(&session_id).expect("session store path"))
            .expect("open session store database");
    connection
        .execute(
            "UPDATE session_step_llm_raw
             SET payload_json = ?1
             WHERE platform_id = ?2 AND company_id = ?3 AND project_id = ?4
               AND session_id = ?5 AND step_index = ?6",
            params![
                "{definitely not json",
                tenant.platform_id().as_ref(),
                tenant.company_id().as_ref(),
                &scope,
                &session_id,
                7i64,
            ],
        )
        .expect("raw payload should be corrupted for the error case");

    let error = session_step_llm_raw_get::<Host>(
        Path((session_id, "legacy".to_string(), 7)),
        Query(query_for(project_path)),
        HeaderMap::new(),
    )
    .await
    .expect_err("invalid raw payload should fail");

    assert_eq!(error.status, axum::http::StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test(flavor = "multi_thread")]
async fn session_ui_save_propagates_session_store_failure() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);

    let project = TempDir::new().expect("project dir");
    let project_path = project.path();
    let session_id = format!("locked-ui-save-{}", std::process::id());
    let mut body = scoped_session(&session_id, "Locked save", "hello", 20);
    let _ = session_ui_save::<Host>(
        Path(session_id.clone()),
        Query(query_for(project_path)),
        HeaderMap::new(),
        Json(body.clone()),
    )
    .await
    .expect("initial session save should succeed");

    let scope = ui_store::resolve_session_scope_id(Some(&project_path.to_string_lossy()), None)
        .expect("project directory should resolve to a scope");
    let turn_id = "turn-locked-save";
    body.steps[0].turn_id = Some(turn_id.to_string());
    crate::raw_commit::register(
        &ui_store::current_tenant_scope(),
        Some(&scope),
        pending_raw_artifact(&session_id, turn_id, 0),
    )
    .expect("raw artifact should buffer");

    let connection =
        Connection::open(ui_store::session_file_path(&session_id).expect("session store path"))
            .expect("open session store database");
    // 作用域解析也会访问数据库；在真正写入会话索引时注入失败，避免提前返回 400。
    connection.execute_batch(
        "CREATE TRIGGER fail_ui_save BEFORE UPDATE ON session_index
         BEGIN SELECT RAISE(ABORT, 'injected session store failure'); END;",
    ).expect("inject session store write failure");

    let error = session_ui_save::<Host>(
        Path(session_id.clone()),
        Query(query_for(project_path)),
        HeaderMap::new(),
        Json(body),
    )
    .await
    .expect_err("session store write failure must fail the request");

    connection.execute_batch("DROP TRIGGER fail_ui_save").expect("remove injected failure");
    assert_eq!(error.status, axum::http::StatusCode::INTERNAL_SERVER_ERROR);
    let claims = crate::raw_commit::claim(
        &ui_store::current_tenant_scope(),
        Some(&scope),
        &session_id,
        &[(turn_id.to_string(), 0)],
    )
    .expect("failed save must retain the raw artifact");
    assert_eq!(claims.raw_artifacts().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
// UI 保存不确认运行时暂存的原始产物，避免界面快照抢先消费提交责任。
async fn session_ui_save_leaves_pending_raw_for_runtime_commit() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);

    let project = TempDir::new().expect("project dir");
    let project_path = project.path();
    let session_id = format!("raw-atomic-save-{}", std::process::id());
    let turn_id = "turn-raw-atomic-save";
    let mut body = scoped_session(&session_id, "Raw atomic save", "hello", 20);
    body.steps[0].turn_id = Some(turn_id.to_string());
    let scope = ui_store::resolve_session_scope_id(Some(&project_path.to_string_lossy()), None)
        .expect("project directory should resolve to a scope");
    crate::raw_commit::register(
        &ui_store::current_tenant_scope(),
        Some(&scope),
        pending_raw_artifact(&session_id, turn_id, 0),
    )
    .expect("raw artifact should buffer");

    let Json(saved) = session_ui_save::<Host>(
        Path(session_id.clone()),
        Query(query_for(project_path)),
        HeaderMap::new(),
        Json(body),
    )
    .await
    .expect("atomic UI save should succeed");
    assert!(saved);
    let raw = ui_store::load_llm_raw_step_scoped(&session_id, 0, Some(&scope))
        .expect("raw read should succeed");
    assert!(raw.is_none(), "UI content save must not commit runtime raw data");
    let stored = ui_store::load_session_scoped(&session_id, Some(&scope))
        .expect("UI content should create the session");
    assert!(stored.calls.is_empty(), "UI content save must not persist calls");
    assert!(stored.steps.is_empty(), "UI content save must not persist steps");
    let claims = crate::raw_commit::claim(
        &ui_store::current_tenant_scope(),
        Some(&scope),
        &session_id,
        &[(turn_id.to_string(), 0)],
    )
    .expect("claim should succeed");
    assert_eq!(claims.raw_artifacts().len(), 1);
    crate::raw_commit::acknowledge(&claims);
}

#[tokio::test(flavor = "multi_thread")]
// 纯文本轮次和工具轮次走相同提交路径，并保证原始产物不会重复写入。
async fn simple_answer_and_tool_rounds_commit_without_raw_duplication() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);

    let project = TempDir::new().expect("project dir");
    let project_path = project.path();
    let scope = ui_store::resolve_session_scope_id(Some(&project_path.to_string_lossy()), None)
        .expect("project directory should resolve to a scope");
    let tenant = ui_store::current_tenant_scope();

    let cases = [
        (
            "e2e-simple-answer",
            "turn-simple",
            vec![serde_json::json!({
                "session_id": "e2e-simple-answer",
                "step_index": 0,
                "model": "provider/model",
                "system": ["system"],
                "messages": [{"role": "user", "content": "hello"}],
                "message_sources": [null],
                "request": {"config": {"model": "provider/model"}, "tools": []},
                "output": {"text": "answer"}
            })],
        ),
        (
            "e2e-tool-rounds",
            "turn-tools",
            vec![
                serde_json::json!({
                    "session_id": "e2e-tool-rounds",
                    "step_index": 0,
                    "model": "provider/model",
                    "system": ["system"],
                    "messages": [{"role": "user", "content": "inspect"}],
                    "message_sources": [null],
                    "request": {
                        "config": {"model": "provider/model"},
                        "tools": [{"name": "shell"}]
                    },
                    "output": {"tool_call": {"id": "call-1", "name": "shell"}}
                }),
                serde_json::json!({
                    "session_id": "e2e-tool-rounds",
                    "step_index": 1,
                    "model": "provider/model",
                    "system": ["system"],
                    "messages": [
                        {"role": "user", "content": "inspect"},
                        {"role": "assistant", "content": "calling shell"},
                        {"role": "tool", "content": "done"}
                    ],
                    "message_sources": [null, null, null],
                    "request": {
                        "config": {"model": "provider/model"},
                        "tools": [{"name": "shell"}]
                    },
                    "output": {"text": "finished"}
                }),
            ],
        ),
    ];

    for (session_id, turn_id, raw_rounds) in cases {
        let mut body = scoped_session(session_id, "E2E raw", "hello", 20);
        body.steps = raw_rounds
            .iter()
            .enumerate()
            .map(|(step_index, _)| ui_models::ChatSessionStep {
                index: u32::try_from(step_index).expect("small step index"),
                turn_id: Some(turn_id.to_string()),
                started_ms: 10 + u64::try_from(step_index).expect("small step index") * 10,
                finished_ms: Some(15 + u64::try_from(step_index).expect("small step index") * 10),
                start_snapshot_path: None,
                finish_snapshot_path: None,
                usage: ui_models::TokenUsage::default(),
                cost_usd: None,
                finish_reason: Some("stop".to_string()),
                model: Some("provider/model".to_string()),
                tool_timings: if session_id == "e2e-tool-rounds" && step_index == 0 {
                    vec![ui_models::ToolTiming {
                        call_id: "call-1".to_string(),
                        name: "shell".to_string(),
                        started_ms: Some(11),
                        finished_ms: Some(14),
                    }]
                } else {
                    Vec::new()
                },
            })
            .collect();
        let artifact =
            session_port::llm_raw::LlmRawArtifact::from_full_raw_rounds(turn_id, &raw_rounds)
                .expect("valid raw artifact");
        let raw_artifacts = artifact
            .rounds
            .into_iter()
            .map(|round| session_port::llm_raw::LlmRawArtifact {
                context: artifact.context.clone(),
                rounds: vec![round],
            })
            .collect::<Vec<_>>();
        let expected_steps = body
            .steps
            .iter()
            .map(|step| {
                session_store::store::LlmRawStepKey::new(
                    step.turn_id.clone().expect("turn id"),
                    step.index,
                )
                .expect("valid raw step key")
            })
            .collect::<Vec<_>>();
        ui_store::commit_session_ui_snapshot_scoped_for_tenant(
            &tenant,
            &body,
            Some(&scope),
            &raw_artifacts,
            &expected_steps,
        )
        .expect("runtime trajectory should commit atomically");

        let connection = Connection::open(
            ui_store::session_file_path(session_id).expect("session database path"),
        )
        .expect("open session database");
        let turn_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM session_llm_raw_turns WHERE project_id = ?1 AND session_id = ?2",
                params![scope, session_id],
                |row| row.get(0),
            )
            .expect("count turn contexts");
        let round_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM session_llm_raw_rounds WHERE project_id = ?1 AND session_id = ?2",
                params![scope, session_id],
                |row| row.get(0),
            )
            .expect("count round deltas");
        assert_eq!(turn_count, 1, "one shared context per turn");
        assert_eq!(round_count, raw_rounds.len() as i64, "one delta per LLM round");

        for (step_index, expected) in raw_rounds.iter().enumerate() {
            let Json(rebuilt) = session_step_llm_raw_get::<Host>(
                Path((
                    session_id.to_string(),
                    turn_id.to_string(),
                    u32::try_from(step_index).expect("small step index"),
                )),
                Query(query_for(project_path)),
                HeaderMap::new(),
            )
            .await
            .expect("rebuilt raw round should load");
            assert_eq!(rebuilt.as_ref(), Some(expected));
        }

        let stored = ui_store::load_session_scoped(session_id, Some(&scope))
            .expect("stored session should exist");
        assert_eq!(
            serde_json::to_value(&stored.steps).expect("serialize stored steps"),
            serde_json::to_value(&body.steps).expect("serialize expected steps")
        );
    }
}



#[tokio::test(flavor = "multi_thread")]
async fn ui_content_save_preserves_runtime_calls_and_steps() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);

    let project = TempDir::new().expect("project dir");
    let project_path = project.path();
    let initial = scoped_session("preserve-calls", "Session", "initial", 20);
    let expected_calls = initial.calls.clone();
    let expected_steps = initial.steps.clone();
    save_runtime_session(project_path, &initial);
    let Json(initial_saved) = session_ui_save::<Host>(
        Path(initial.id.clone()),
        Query(query_for(project_path)),
        HeaderMap::new(),
        Json(initial.clone()),
    )
    .await
    .expect("initial session save should succeed");
    assert!(initial_saved);

    let mut snapshot = initial;
    snapshot.messages.push(ui_models::ChatMessage {
        content: "updated".to_string(),
        ..snapshot.messages[0].clone()
    });
    snapshot.message_ids.push(Some("message-2".to_string()));
    snapshot.calls.clear();
    snapshot.steps.clear();
    let Json(snapshot_saved) = session_ui_save::<Host>(
        Path(snapshot.id.clone()),
        Query(query_for(project_path)),
        HeaderMap::new(),
        Json(snapshot),
    )
    .await
    .expect("UI snapshot save should succeed");
    assert!(snapshot_saved);

    let Json(loaded) = session_ui_get::<Host>(
        Path("preserve-calls".to_string()),
        Query(query_for(project_path)),
        HeaderMap::new(),
    )
    .await
    .expect("saved session should load");
    let loaded = loaded.expect("saved session");
    assert_eq!(loaded.calls, expected_calls);
    assert_eq!(
        serde_json::to_value(loaded.steps.into_iter().map(|step| serde_json::from_value::<ui_models::ChatSessionStep>(serde_json::to_value(step).expect("serialize step")).expect("decode flattened step")).collect::<Vec<_>>())
            .expect("serialize loaded steps"),
        serde_json::to_value(expected_steps).expect("serialize expected steps")
    );
    assert_eq!(loaded.messages[0].content, "initial");
    assert_eq!(loaded.messages[1].content, "updated");
}

#[tokio::test(flavor = "multi_thread")]
// 归档是作用域内状态而非删除操作，归档列表与活动列表必须保持互斥。
async fn ui_snapshot_handlers_cover_archived_scope_and_errors() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);

    let project = TempDir::new().expect("project dir");
    let project_path = project.path();

    let mismatch = session_ui_save::<Host>(
        Path("route-id".to_string()),
        Query(query_for(project_path)),
        HeaderMap::new(),
        Json(session("body-id", "Mismatch")),
    )
    .await
    .expect_err("body id mismatch should fail");
    assert_eq!(mismatch.status, axum::http::StatusCode::BAD_REQUEST);
    assert_eq!(mismatch.to_string(), "body.id does not match session_id");

    let Json(saved_archived) = session_archived_put::<Host>(
        Query(query_for(project_path)),
        HeaderMap::new(),
        Json(vec!["archived-a".to_string(), "archived-a".to_string(), "archived-b".to_string()]),
    )
    .await
    .expect("archived ids should save");
    assert!(saved_archived);

    let Json(mut archived) = session_archived_get::<Host>(Query(query_for(project_path)), HeaderMap::new())
        .await
        .expect("archived ids should load");
    archived.sort();
    assert_eq!(archived, vec!["archived-a".to_string(), "archived-b".to_string()]);

    let Json(initial_scope) = session_scope_get::<Host>().await.expect("current scope should load");
    assert_eq!(initial_scope, None);

    let Json(scope_saved) = session_scope_put::<Host>(Json(GatewaySessionScopeBody {
        scope: Some("manual-scope".to_string()),
    }))
    .await
    .expect("scope should save");
    assert!(scope_saved);

    let Json(scope) = session_scope_get::<Host>().await.expect("scope should load");
    assert_eq!(scope.as_deref(), Some("manual-scope"));

    let Json(cleared) = session_scope_put::<Host>(Json(GatewaySessionScopeBody { scope: None }))
        .await
        .expect("scope should clear");
    assert!(cleared);
    assert_eq!(session_scope_get::<Host>().await.expect("scope get").0, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ui_snapshot_handlers_return_empty_results_for_unknown_session() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);

    let project = TempDir::new().expect("project dir");
    let project_path = project.path();
    let session_id = format!("missing-ui-session-{}", std::process::id());

    let Json(loaded) =
        session_ui_get::<Host>(Path(session_id.clone()), Query(query_for(project_path)), HeaderMap::new())
            .await
            .expect("unknown scoped session should be handled");
    assert!(loaded.is_none());

    let Json(previews) = session_ui_previews::<Host>(Query(query_for(project_path)), HeaderMap::new())
        .await
        .expect("empty scoped previews should be handled");
    assert!(previews.is_empty());

    let Json(archived) = session_archived_get::<Host>(Query(query_for(project_path)), HeaderMap::new())
        .await
        .expect("empty archived ids should be handled");
    assert!(archived.is_empty());

    let scope = ui_store::resolve_session_scope_id(Some(&project_path.to_string_lossy()), None)
        .expect("project directory should resolve to a scope");
    ui_store::set_session_scope(Some(&scope));

    let Json(meta) = session_ui_preview_meta::<Host>(
        Path(session_id.clone()),
        Query(InstanceQuery { directory: None }),
        HeaderMap::new(),
    )
    .await
    .expect("unknown preview metadata should be handled");
    assert!(meta.is_none());

    let Json(any_session) = session_ui_get_any::<Host>(Path(session_id))
        .await
        .expect("unknown cross-project session should be handled");
    assert!(any_session.is_none());

    ui_store::set_session_scope(None);
}

#[tokio::test(flavor = "multi_thread")]
async fn session_archived_put_empty_list_clears_scope() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);

    let project = TempDir::new().expect("project dir");
    let project_path = project.path();

    let _ = session_archived_put::<Host>(
        Query(query_for(project_path)),
        HeaderMap::new(),
        Json(vec!["archived-a".to_string(), "archived-b".to_string()]),
    )
    .await
    .expect("archived ids should save");

    let Json(cleared) =
        session_archived_put::<Host>(Query(query_for(project_path)), HeaderMap::new(), Json(Vec::new()))
            .await
            .expect("empty archived ids should clear the scope");
    assert!(cleared);

    let Json(archived) = session_archived_get::<Host>(Query(query_for(project_path)), HeaderMap::new())
        .await
        .expect("cleared archived ids should load");
    assert!(archived.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn session_ui_get_maps_invalid_json_llm_raw_to_internal_error() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);

    let project = TempDir::new().expect("project dir");
    let project_path = project.path();
    let scope = ui_store::resolve_session_scope_id(Some(&project_path.to_string_lossy()), None)
        .expect("project directory should resolve to a scope");
    let session_id = format!("invalid-raw-session-{}", std::process::id());
    let mut session = session(&session_id, "Invalid JSON");
    session.steps[0].index = 7;
    save_runtime_session(project_path, &session);
    ui_store::persist_llm_raw_step(
        &session_id,
        7,
        &serde_json::json!({"valid": true}),
        Some(&scope),
    )
    .expect("raw payload should persist before injection");
    let Json(saved) = session_ui_save::<Host>(
        Path(session_id.clone()),
        Query(query_for(project_path)),
        HeaderMap::new(),
        Json(session),
    )
    .await
    .expect("session containing invalid raw step should save");
    assert!(saved);
    let tenant = ui_store::current_tenant_scope();
    let connection =
        Connection::open(ui_store::session_file_path(&session_id).expect("session store path"))
            .expect("open session store database");
    connection
        .execute(
            "UPDATE session_step_llm_raw
             SET payload_json = ?1
             WHERE platform_id = ?2 AND company_id = ?3 AND project_id = ?4
               AND session_id = ?5 AND step_index = ?6",
            params![
                "{definitely not json",
                tenant.platform_id().as_ref(),
                tenant.company_id().as_ref(),
                &scope,
                &session_id,
                7i64,
            ],
        )
        .expect("raw payload should be corrupted for the error case");

    let error =
        session_ui_get::<Host>(Path(session_id.clone()), Query(query_for(project_path)), HeaderMap::new())
            .await
            .expect_err("invalid raw payload should fail");
    assert_eq!(error.status, axum::http::StatusCode::INTERNAL_SERVER_ERROR);

    let Json(without_raw) = session_ui_get_without_raw::<Host>(
        Path(session_id),
        Query(query_for(project_path)),
        HeaderMap::new(),
    )
    .await
    .expect("lightweight session load should skip invalid raw payloads");
    assert!(without_raw.is_some());
}

#[tokio::test(flavor = "multi_thread")]
// 相同会话标识可存在于不同租户，所有快照端点都必须使用复合作用域查找。
async fn ui_snapshot_handlers_isolate_same_session_id_across_tenants() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);
    let project = ui_ops_test_home().join("tenant-shared-project");
    std::fs::create_dir_all(&project).expect("create shared project");
    let tenant_a = vw_api_transport::TenantScope::new("platform-a", "company-a").expect("tenant A");
    let tenant_b = vw_api_transport::TenantScope::new("platform-b", "company-b").expect("tenant B");
    let session_a = scoped_session("tenant-shared-session", "tenant A", "alpha", 10);
    let session_b = scoped_session("tenant-shared-session", "tenant B", "beta", 20);

    // UI 保存不能发布新会话；先由运行时建立各租户的独立历史。
    ui_store::with_tenant_scope(tenant_a.clone(), async {
        save_runtime_session(&project, &session_a);
    }).await;
    ui_store::with_tenant_scope(tenant_b.clone(), async {
        save_runtime_session(&project, &session_b);
    }).await;

    let save_a = ui_store::with_tenant_scope(
        tenant_a.clone(),
        session_ui_save::<Host>(
            Path(session_a.id.clone()),
            Query(query_for(&project)),
            HeaderMap::new(),
            Json(session_a),
        ),
    )
    .await
    .expect("save tenant A");
    let save_b = ui_store::with_tenant_scope(
        tenant_b.clone(),
        session_ui_save::<Host>(
            Path(session_b.id.clone()),
            Query(query_for(&project)),
            HeaderMap::new(),
            Json(session_b),
        ),
    )
    .await
    .expect("save tenant B");
    assert!(save_a.0 && save_b.0);

    let loaded_a = ui_store::with_tenant_scope(
        tenant_a,
        session_ui_get::<Host>(
            Path("tenant-shared-session".to_owned()),
            Query(query_for(&project)),
            HeaderMap::new(),
        ),
    )
    .await
    .expect("load tenant A")
    .0
    .expect("tenant A session");
    let loaded_b = ui_store::with_tenant_scope(
        tenant_b,
        session_ui_get::<Host>(
            Path("tenant-shared-session".to_owned()),
            Query(query_for(&project)),
            HeaderMap::new(),
        ),
    )
    .await
    .expect("load tenant B")
    .0
    .expect("tenant B session");
    assert_eq!(loaded_a.title, "tenant A");
    assert_eq!(loaded_b.title, "tenant B");
    assert_eq!(loaded_a.messages[0].content, "alpha");
    assert_eq!(loaded_b.messages[0].content, "beta");
}

#[tokio::test(flavor = "multi_thread")]
async fn session_ui_save_returns_conflict_for_stale_content() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    let project = TempDir::new().expect("project dir");
    let session_id = "ui-save-version-conflict";
    let newer = scoped_session(session_id, "Newer", "new content", 200);
    let _ = session_ui_save::<Host>(
        Path(session_id.to_string()),
        Query(query_for(project.path())),
        HeaderMap::new(),
        Json(newer),
    )
    .await
    .expect("save newer content");
    let stale = scoped_session(session_id, "Older", "old content", 100);
    let error = session_ui_save::<Host>(
        Path(session_id.to_string()),
        Query(query_for(project.path())),
        HeaderMap::new(),
        Json(stale),
    )
    .await
    .expect_err("stale content must fail");
    assert_eq!(error.status, axum::http::StatusCode::CONFLICT);
}

#[tokio::test(flavor = "multi_thread")]
async fn agent_unified_selection_summary_projects_server_owned_identity() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    let project = TempDir::new().unwrap();
    let body = scoped_session("unified-summary", "Summary", "secret-body", 20);
    let scope = save_runtime_session(project.path(), &body);
    let definition = config_agent::AgentDefinitionConfig {
        label: Some("已固化的名称".into()),
        runtime: config_agent_profile::AgentRuntime::Acp { backend: "codex".into() },
        system_prompt: Some("DO_NOT_PROJECT_RULES".into()),
        ..Default::default()
    };
    session_engine::binding_store::save_scoped(
        agent_paths::paths().home.clone(), ui_store::current_tenant_scope(),
        &scope,
        &body.id,
        &session_engine::agent_binding::AgentBinding::from_definition(
            "acp-codex".into(),
            &definition,
        ),
    )
    .await
    .unwrap();
    let Json(summary) =
        session_ui_summary::<Host>(Path(body.id), Query(query_for(project.path())), HeaderMap::new())
            .await
            .unwrap();
    let encoded = serde_json::to_value(summary).unwrap();
    assert_eq!(encoded["agent_binding"]["agent"], "acp-codex");
    assert_eq!(encoded["agent_binding"]["acp_agent"], "codex");
    assert_eq!(encoded["agent_binding"]["label"], "已固化的名称");
    assert!(!encoded.to_string().contains("DO_NOT_PROJECT_RULES"));
    assert!(encoded.get("messages").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn gateway_first_response_ui_save_cannot_publish_a_new_session() {
    let _env = super::env_lock().lock().await;
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    let project = TempDir::new().unwrap();
    let session_id = format!("unpublished-ui-{}", uuid::Uuid::new_v4());
    let mut snapshot = scoped_session(&session_id, "Draft title", "draft text", 20);
    snapshot.messages.push(ui_models::ChatMessage {
        role: ui_models::ChatRole::Assistant,
        content: "client-supplied answer".into(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    });
    let query = || Query(query_for(project.path()));
    let Json(saved) =
        session_ui_save::<Host>(Path(session_id.clone()), query(), HeaderMap::new(), Json(snapshot))
            .await
            .unwrap();
    assert!(saved);
    let Json(stored) =
        session_ui_get::<Host>(Path(session_id.clone()), query(), HeaderMap::new()).await.unwrap();
    assert!(stored.unwrap().title.is_empty());
    let Json(preview) =
        session_ui_preview_meta::<Host>(Path(session_id.clone()), query(), HeaderMap::new()).await.unwrap();
    assert!(preview.is_some(), "pending root remains discoverable");
    let scope =
        ui_store::resolve_session_scope_id(Some(&project.path().to_string_lossy()), None).unwrap();
    assert!(
        !ui_store::has_committed_first_response(
            &ui_store::current_tenant_scope(),
            &scope,
            &session_id
        )
        .unwrap()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn session_history_ui_save_rejects_newer_incomplete_content_with_conflict() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    let project = TempDir::new().unwrap();
    let original = scoped_session("history-save-conflict", "Keep", "original question", 100);
    save_runtime_session(project.path(), &original);
    for empty in [false, true] {
        let mut incomplete = scoped_session(&original.id, "Wrong", "next question", 200);
        if empty {
            incomplete.messages.clear();
            incomplete.message_ids.clear();
        }
        let error = session_ui_save::<Host>(
            Path(original.id.clone()),
            Query(query_for(project.path())),
            HeaderMap::new(),
            Json(incomplete),
        )
        .await
        .expect_err("ordinary save must preserve existing history");
        assert_eq!(error.status, axum::http::StatusCode::CONFLICT);
        let Json(loaded) = session_ui_get::<Host>(
            Path(original.id.clone()),
            Query(query_for(project.path())),
            HeaderMap::new(),
        )
        .await
        .unwrap();
        let loaded = loaded.unwrap();
        assert_eq!(loaded.title, original.title);
        assert_eq!(loaded.messages.len(), 1);
        assert_eq!(loaded.messages[0].content, "original question");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn session_history_ui_saves_accept_confirmed_failed_turn_ids() {
    use crate::stream::{
        StreamTrajectoryRecorder, commit_stream_session_trajectory,
        preallocate_stream_turn_message_ids, reserve_stream_agent_session,
    };
    use axum::http::StatusCode;

    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    let project = TempDir::new().unwrap();
    let directory = project.path().to_string_lossy();
    let tenant = ui_store::current_tenant_scope();
    let scope = ui_store::resolve_session_scope_id_for_tenant(&tenant, Some(&directory), None)
        .unwrap();
    let session_id = "failed-turn-ui-save";
    let ids = preallocate_stream_turn_message_ids().unwrap();
    reserve_stream_agent_session(&tenant, &scope, session_id, &directory, 10).unwrap();
    commit_stream_session_trajectory(
        &tenant, Some(&scope), session_id, "first question", "model failed",
        None, &ids, &StreamTrajectoryRecorder::new(ids.assistant_id.clone()), 10, 20, None,
    )
    .unwrap();
    let mut snapshot =
        ui_store::load_session_scoped_for_tenant(&tenant, session_id, Some(&scope)).unwrap();
    let path = || Path(session_id.to_owned());
    let query = || Query(query_for(project.path()));
    let mut delta = ui_models::SessionMessageDelta {
        session_id: session_id.to_owned(),
        expected_updated_ms: snapshot.updated_ms,
        updated_ms: snapshot.updated_ms + 1,
        upserts: vec![ui_models::SessionMessageRecord {
            seq_no: 1,
            message_id: None,
            message: snapshot.messages[1].clone(),
        }],
        truncate_after: None,
    };
    let conflict = session_ui_message_delta::<Host>(path(), query(), HeaderMap::new(), Json(delta.clone()))
        .await.unwrap_err();
    assert_eq!(conflict.status, StatusCode::CONFLICT);
    delta.upserts[0].message_id = Some(ids.assistant_id.clone());
    snapshot.updated_ms = delta.updated_ms + 1;
    let Json(saved) = session_ui_message_delta::<Host>(path(), query(), HeaderMap::new(), Json(delta))
        .await.unwrap();
    assert_eq!(saved.upserted_rows, 1);

    let mut next_user = snapshot.messages[0].clone();
    next_user.content = "continue".into();
    snapshot.messages.push(next_user);
    snapshot.message_ids = vec![None, None, None];
    let conflict = session_ui_save::<Host>(path(), query(), HeaderMap::new(), Json(snapshot.clone()))
        .await.unwrap_err();
    assert_eq!(conflict.status, StatusCode::CONFLICT);
    snapshot.message_ids = vec![Some(ids.user_id), Some(ids.assistant_id), None];
    let Json(saved) = session_ui_save::<Host>(path(), query(), HeaderMap::new(), Json(snapshot))
        .await.unwrap();
    assert!(saved);
    let Json(reopened) = session_ui_get::<Host>(path(), query(), HeaderMap::new()).await.unwrap();
    let reopened = reopened.unwrap();
    assert_eq!(reopened.messages.len(), 3);
    assert_eq!(reopened.messages[1].content, "model failed");
    assert_eq!(reopened.messages[2].content, "continue");
}

#[tokio::test(flavor = "multi_thread")]
async fn ui_snapshot_handlers_round_trip_scoped_sessions_and_metadata() {
    let _guard = UI_OPS_TEST_LOCK.lock().await;
    ensure_test_home();
    ui_store::set_session_scope(None);

    let project_a = TempDir::new().expect("project A dir");
    let project_b = TempDir::new().expect("project B dir");
    let project_a_path = project_a.path();
    let project_b_path = project_b.path();
    let body_a = scoped_session("ui-round-trip", "Project A", "project-a", 20);
    let body_b = scoped_session("ui-round-trip", "Project B", "project-b", 30);
    save_runtime_session(project_a_path, &body_a);
    save_runtime_session(project_b_path, &body_b);

    let Json(saved_a) = session_ui_save::<Host>(
        Path(body_a.id.clone()),
        Query(query_for(project_a_path)),
        HeaderMap::new(),
        Json(body_a.clone()),
    )
    .await
    .expect("project A session save should succeed");
    let Json(saved_b) = session_ui_save::<Host>(
        Path(body_b.id.clone()),
        Query(query_for(project_b_path)),
        HeaderMap::new(),
        Json(body_b.clone()),
    )
    .await
    .expect("project B session save should succeed");
    assert!(saved_a && saved_b);

    let Json(loaded_a) =
        session_ui_get::<Host>(Path(body_a.id.clone()), Query(query_for(project_a_path)), HeaderMap::new())
            .await
            .expect("project A session get should succeed");
    let Json(loaded_b) =
        session_ui_get::<Host>(Path(body_b.id.clone()), Query(query_for(project_b_path)), HeaderMap::new())
            .await
            .expect("project B session get should succeed");
    assert_eq!(loaded_a.expect("project A session").messages[0].content, "project-a");
    assert_eq!(loaded_b.expect("project B session").messages[0].content, "project-b");

    let Json(previews_a) =
        session_ui_previews::<Host>(Query(InstanceQuery { directory: None }), headers_for(project_a_path))
            .await
            .expect("project A previews should load");
    let Json(previews_b) =
        session_ui_previews::<Host>(Query(InstanceQuery { directory: None }), headers_for(project_b_path))
            .await
            .expect("project B previews should load");
    assert_eq!(previews_a[0].title, body_a.title);
    assert_eq!(previews_a[0].last_content.as_deref(), Some("project-a"));
    assert_eq!(previews_b[0].title, body_b.title);
    assert_eq!(previews_b[0].last_content.as_deref(), Some("project-b"));

    let scope_a = ui_store::resolve_session_scope_id(Some(&project_a_path.to_string_lossy()), None)
        .expect("project A directory should resolve to a scope");
    let scope_b = ui_store::resolve_session_scope_id(Some(&project_b_path.to_string_lossy()), None)
        .expect("project B directory should resolve to a scope");
    assert_ne!(scope_a, scope_b);

    let todo_a = GatewaySessionTodoItem {
        id: "todo-shared".to_string(),
        content: "project-a-todo".to_string(),
        status: TodoStatus::Pending,
        priority: TodoPriority::Medium,
    };
    let todo_b = GatewaySessionTodoItem { content: "project-b-todo".to_string(), ..todo_a.clone() };
    let Json(saved_todos_a) = crate::session_ops::session_todo_put::<Host>(
        Path(body_a.id.clone()),
        Query(query_for(project_a_path)),
        HeaderMap::new(),
        Json(GatewaySessionTodoPutBody { todos: vec![todo_a.clone()] }),
    )
    .await
    .expect("project A todos should save");
    let Json(saved_todos_b) = crate::session_ops::session_todo_put::<Host>(
        Path(body_b.id.clone()),
        Query(query_for(project_b_path)),
        HeaderMap::new(),
        Json(GatewaySessionTodoPutBody { todos: vec![todo_b.clone()] }),
    )
    .await
    .expect("project B todos should save");
    assert!(saved_todos_a && saved_todos_b);
    let Json(todos_a) = crate::session_ops::session_todo_get::<Host>(
        Path(body_a.id.clone()),
        Query(query_for(project_a_path)),
        HeaderMap::new(),
    )
    .await
    .expect("project A todos should load");
    let Json(todos_b) = crate::session_ops::session_todo_get::<Host>(
        Path(body_b.id.clone()),
        Query(query_for(project_b_path)),
        HeaderMap::new(),
    )
    .await
    .expect("project B todos should load");
    let mut expected_todo_a = todo_a;
    expected_todo_a.id = "1".to_string();
    let mut expected_todo_b = todo_b;
    expected_todo_b.id = "1".to_string();
    assert_eq!(todos_a, vec![expected_todo_a]);
    assert_eq!(todos_b, vec![expected_todo_b]);

    let agent_a = agent_session("agent-shared", &scope_a, "Agent A", 20);
    let agent_b = agent_session("agent-shared", &scope_b, "Agent B", 30);
    ui_store::save_agent_session_scoped(&agent_a, Some(&scope_a))
        .expect("project A agent metadata path");
    ui_store::save_agent_session_scoped(&agent_b, Some(&scope_b))
        .expect("project B agent metadata path");
    assert_eq!(
        ui_store::load_agent_session_scoped("agent-shared", Some(&scope_a))
            .expect("project A agent metadata")
            .title,
        "Agent A"
    );
    assert_eq!(
        ui_store::load_agent_session_scoped("agent-shared", Some(&scope_b))
            .expect("project B agent metadata")
            .title,
        "Agent B"
    );

    ui_store::persist_llm_raw_step(
        &body_a.id,
        0,
        &serde_json::json!({"messages": [{"role": "user", "content": "hello"}]}),
        Some(&scope_a),
    )
    .expect("raw payload should persist");
    let Json(with_raw) =
        session_ui_get::<Host>(Path(body_a.id.clone()), Query(query_for(project_a_path)), HeaderMap::new())
            .await
            .expect("raw payload should load");
    let steps = with_raw.expect("session with raw").steps;
    assert_eq!(
        serde_json::to_value(&steps[0]).unwrap()["llm_raw"]["messages"][0]["content"],
        "hello"
    );
    ui_store::set_session_scope(Some(&scope_b));

    let Json(meta) = session_ui_preview_meta::<Host>(
        Path(body_b.id.clone()),
        Query(InstanceQuery { directory: None }),
        HeaderMap::new(),
    )
    .await
    .expect("preview meta should load");
    assert_eq!(meta.expect("preview meta").title, body_b.title);

    let Json(path) =
        session_path_get::<Host>(Path(body_b.id.clone())).await.expect("session path should load");
    let path = std::path::PathBuf::from(path.expect("session path"));
    assert!(path.exists());
    let connection = rusqlite::Connection::open(&path).expect("open shared database");
    let scoped_rows: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM session_index
             WHERE platform_id = ?1 AND company_id = ?2 AND session_id = ?3",
            rusqlite::params![
                vw_api_transport::DEFAULT_PLATFORM_ID,
                vw_api_transport::DEFAULT_COMPANY_ID,
                &body_a.id,
            ],
            |row| row.get(0),
        )
        .expect("count scoped session rows");
    assert_eq!(scoped_rows, 2);
    assert!(!old_project_database_path(&scope_a).exists());
    assert!(!old_project_database_path(&scope_b).exists());

    let Json(any_session) =
        session_ui_get_any::<Host>(Path(body_b.id.clone())).await.expect("any session should load");
    assert_eq!(any_session.expect("any session").title, body_b.title);

    ui_store::set_session_scope(None);
}

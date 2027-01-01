use super::*;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use gateway_resumable_stream::{CollaborationRequest, CollaborationScope, global_stream_store};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tower::ServiceExt;
use vw_api_transport::{ProjectScope, UserId};

async fn request(
    tenant: &TenantScope,
    dir: &str,
    path: &str,
    seq: Option<u64>,
) -> (StatusCode, Value) {
    let response = router::<()>()
        .layer(Extension(tenant.clone()))
        .oneshot(
            Request::builder()
                .method(if seq.is_some() { "POST" } else { "GET" })
                .uri(path)
                .header("x-directory", dir)
                .header("content-type", "application/json")
                .body(Body::from(json!({"expected_seq":seq}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn collab_17_http_scope_version_archive_and_exact_stop() {
    use crate::session::session::{CreateInput, create_next};
    let _lock = crate::test_support::global_async_env_lock().lock().await;
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "http://127.0.0.1:1/v1",
        Some("synthetic-key"),
    )
    .await;
    let tenant = TenantScope::default();
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().canonicalize().unwrap().to_string_lossy().into_owned();
    crate::project::from_directory(&tenant, dir.clone()).await.unwrap();
    let directory = dir.clone();
    let (mut parent, other) =
        super::super::shared::with_tenant_instance(tenant.clone(), dir.clone(), move || {
            Box::pin(async move {
                let create = || {
                    create_next(CreateInput {
                        directory: directory.clone(),
                        parent_id: None,
                        permission: None,
                        title: None,
                    })
                };
                Ok((create().await.unwrap(), create().await.unwrap()))
            })
        })
        .await
        .unwrap();
    let project = ProjectScope::new(tenant.clone(), parent.project_id.clone().into()).unwrap();
    let principal = tenant.user_id().as_ref();
    let store = session_store::ui_store::runtime_session_store().unwrap();
    let chat = serde_json::from_value(json!({
        "id":parent.id,"title":"test",
        "messages":[{"role":"User","content":"hello"}],"message_ids":["msg"]
    }))
    .unwrap();
    store.save_session(&project, &chat).unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let snapshot: vw_api_session::CollaborationSnapshot = serde_json::from_value(json!({
        "parent_session_id":parent.id,"parent_message_id":"msg","request_id":id,"run_id":"run",
        "seq":1,"plan_version":1,"status":"accepted","created_at_ms":1,"updated_at_ms":1,
        "summary":"","actions":[],"attempts":[]
    }))
    .unwrap();
    store.register_collaboration(&project, principal, "digest", false, "owner", &snapshot).unwrap();
    let mut older = snapshot.clone();
    older.run.run_id = "previous".into();
    older.run.request_id = "previous-request".into();
    store.register_collaboration(&project, principal, "other", false, "owner", &older).unwrap();
    let mut missing = older.clone();
    missing.run.parent_message_id = "missing".into();
    missing.run.run_id = "unpublished".into();
    missing.run.request_id = "missing-request".into();
    store.register_collaboration(&project, principal, "missing", false, "owner", &missing).unwrap();
    let streams = global_stream_store();
    let pending_id = uuid::Uuid::new_v4().to_string();
    let pending = streams
        .open_collaboration(
            &CollaborationScope::new(project.clone(), principal).unwrap(),
            &pending_id,
            &CollaborationRequest {
                parent_session_id: None,
                body: Value::Null,
                permissions: Value::Null,
                model: Value::Null,
            },
            None,
        )
        .unwrap();
    let response = router::<()>()
        .layer(Extension(tenant.clone()))
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/chat/collaboration/stream/{pending_id}/stop"))
                .header("x-directory", dir.as_str())
                .header("content-type", "application/json")
                .body(Body::from(r#"{"parent_session_id":null}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(pending.subscription.pending_cancellation(), Some(true));
    drop(pending);

    let producer = streams
        .open_collaboration(
            &CollaborationScope::new(project.clone(), principal).unwrap(),
            &id,
            &CollaborationRequest {
                parent_session_id: Some(parent.id.clone()),
                body: Value::Null,
                permissions: Value::Null,
                model: Value::Null,
            },
            None,
        )
        .unwrap()
        .producer
        .unwrap();
    let chat = streams
        .open_chat(tenant.clone(), id, "ordinary".into(), None, Some(parent.id.clone()))
        .unwrap()
        .producer
        .unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    producer.install_cancellation(move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    let ordinary = Arc::new(AtomicUsize::new(0));
    let count = ordinary.clone();
    chat.install_cancellation(move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    let list = format!("/session/{}/collaborations", parent.id);
    let detail = format!("{list}/run");
    let stop = format!("{detail}/stop");
    let foreign = tenant.clone().with_user_id(UserId::new("other").unwrap());
    for path in ["/chat/collaboration/runs", &list] {
        let (status, page) = request(&tenant, &dir, &format!("{path}?limit=1"), None).await;
        assert_eq!(page["next_cursor"], "1:run");
        let (_, second) =
            request(&tenant, &dir, &format!("{path}?limit=1&cursor=1%3Arun"), None).await;
        assert_eq!(second["runs"][0]["run_id"], "previous");
        assert!(second["next_cursor"].is_null());
        assert_eq!(status, StatusCode::OK);
        assert_eq!(page["runs"][0]["run_id"], "run");
        assert!(
            !request(&foreign, &dir, path, None)
                .await
                .1
                .to_string()
                .contains(snapshot.run.request_id.as_str())
        );
    }
    assert_eq!(
        request(&tenant, &dir, &format!("{list}/unpublished"), None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(request(&tenant, "/wrong", &stop, Some(1)).await.0, StatusCode::NOT_FOUND);
    assert_eq!(request(&foreign, &dir, &detail, None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(request(&foreign, &dir, &stop, Some(1)).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        request(&tenant, &dir, &stop.replace(&parent.id, &other.id), Some(1)).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(request(&tenant, &dir, &stop, Some(0)).await.0, StatusCode::CONFLICT);
    parent.time.archived = Some(10);
    store.save_agent_session(&project, &parent).unwrap();
    let (status, body) = request(&tenant, &dir, &detail, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["recent_events"][0]["seq"], 1);
    let decoded: vw_api_session::CollaborationSnapshot =
        serde_json::from_value(body.clone()).unwrap();
    assert_eq!(decoded.run.run_id, "run");
    assert_eq!(body["actions"], json!(["view_details"]));
    assert_eq!(request(&tenant, &dir, &stop, Some(1)).await.0, StatusCode::CONFLICT);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    parent.time.archived = None;
    store.save_agent_session(&project, &parent).unwrap();
    for _ in 0..2 {
        let (status, body) = request(&tenant, &dir, &stop, Some(1)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["stop_requested"], true);
        assert_eq!(body["status"], "accepted");
    }
    store
        .interrupt_collaboration(&project, principal, &snapshot, 2, |owner| owner == "owner")
        .unwrap();
    let (status, body) = request(&tenant, &dir, &stop, Some(1)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "interrupted");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(ordinary.load(Ordering::SeqCst), 0);
}

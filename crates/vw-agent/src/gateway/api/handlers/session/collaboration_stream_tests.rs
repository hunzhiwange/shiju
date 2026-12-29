use axum::{
    Extension,
    body::Body,
    http::{Request, StatusCode},
    response::Response,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tower::ServiceExt;
use vw_api_transport::{ProjectScope, TenantScope};

const STREAM: &str = "/chat/collaboration/stream";

fn request(text: &str) -> Value {
    json!({"messages":[{"role":"user","content":text}],"model":"model-recovery/original",
           "options":{"collaboration":{"mode":"direct","body":text,"selection":{"keys":["east","west"]}}}})
}

async fn post(dir: &str, path: &str, key: &str, body: &Value, cursor: Option<u64>) -> Response {
    let mut req = Request::post(path)
        .header("x-directory", dir)
        .header("content-type", "application/json")
        .header("x-vw-stream-request-id", key);
    if let Some(cursor) = cursor {
        req = req.header("last-event-id", cursor.to_string());
    }
    super::router()
        .with_state(super::session_ops::session_ops_tests::state())
        .layer(Extension(TenantScope::default()))
        .oneshot(req.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap()
}

async fn events(response: Response) -> Vec<Value> {
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = tokio::time::timeout(
        Duration::from_secs(60),
        axum::body::to_bytes(response.into_body(), usize::MAX),
    )
    .await
    .unwrap()
    .unwrap();
    String::from_utf8(bytes.to_vec())
        .unwrap()
        .lines()
        .filter_map(|s| s.strip_prefix("data:"))
        .map(|data| serde_json::from_str(data).unwrap())
        .collect()
}

#[tokio::test]
async fn collab_27_ordinary_chat_rejects_collaboration() {
    assert_eq!(
        post("/", "/chat/stream", "wrong", &request("inspect"), None).await.status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        post("/", STREAM, "missing", &json!({"messages":[]}), None).await.status(),
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn collab_27_unregistered_plan_fails_closed() {
    // Keep this negative case independent of production planner registration.
    let mut body = request("plan");
    body["options"]["collaboration"]["mode"] = json!("plan");
    let response = axum::Router::new()
        .route(STREAM, axum::routing::post(super::stream::collaboration_stream))
        .layer(Extension(super::collaboration::Registered::default()))
        .layer(Extension(TenantScope::default()))
        .oneshot(
            Request::post(STREAM)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let bytes = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap()["error"],
        "insufficient_capability"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn collab_27_real_stream_reconnect_stop_and_parent_commit() {
    use super::collaboration::run_tests::scripted;
    use gateway_resumable_stream::{CollaborationScope, global_stream_store};
    use gateway_session::child_acceptance::HttpMode;
    let _lock = crate::test_support::global_async_env_lock().lock().await;
    let _http = HttpMode(
        std::env::var_os("VW_RECOVERY_WINDOW_HTTP"),
        agent_env::get("VW_AGCOLLAB_ENTRY_KEY"),
    );
    unsafe {
        std::env::set_var("VW_RECOVERY_WINDOW_HTTP", "1");
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        &format!("http://{address}/v1"),
        Some("synthetic-key"),
    )
    .await;
    crate::config::update(json!({"providers":{"model-recovery":{"models":{
        "original":{"status":"active","tool_call":true},"one":{"status":"active","tool_call":true},"two":{"status":"active","tool_call":true}
    }}}})).await.unwrap();
    crate::provider::provider::invalidate_cache().await;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let gate = Arc::new(tokio::sync::Notify::new());
    let resume = gate.clone();
    let app = axum::Router::new().fallback(
        axum::routing::get(|| async {
            axum::Json(json!({"data":[{"id":"one"},{"id":"two"},{"id":"original"}]}))
        })
        .post(move |axum::Json(body): axum::Json<Value>| {
            let wait = resume.clone();
            let tx = tx.clone();
            async move {
                if body["model"] == "original"
                    && body["messages"].to_string().contains("lost-parent")
                {
                    wait.notified().await;
                }
                scripted(body, tx).await
            }
        }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().canonicalize().unwrap();
    let dir = path.to_string_lossy().into_owned();
    let role = |m: &str| {
        json!({"permission":{"*":"allow","file_read":"ask"},"enabled":true,"allow_as_subagent":true,
        "provider":"model-recovery","model":m,"force_model_selection":true,"allowed_tools":["file_read","AgentTool"]})
    };
    crate::config::update_project(&path, json!({"agents":{"east":role("one"),"west":role("two")}}))
        .await
        .unwrap();
    std::fs::write(path.join("sample"), "sample").unwrap();
    let tenant = TenantScope::default();
    let (project, _) = crate::project::from_directory(&tenant, dir.clone()).await.unwrap();
    let scope = ProjectScope::new(tenant, project.id.into()).unwrap();
    let principal = scope.user_id().as_ref();
    let store = session_store::ui_store::runtime_session_store().unwrap();
    let key = uuid::Uuid::new_v4().to_string();
    let body = request("collab-marker normal inspect");
    let (first, second) =
        tokio::join!(post(&dir, STREAM, &key, &body, None), post(&dir, STREAM, &key, &body, None));
    let parent = first.headers()["x-vw-session-id"].to_str().unwrap().to_owned();
    assert_eq!(second.headers()["x-vw-session-id"], parent.as_str());
    drop(first);
    let log = events(second).await;
    assert_eq!(log[0]["status"], "accepted");
    assert!(log.last().unwrap()["usage"]["input_tokens"].as_i64().unwrap() > 0);
    assert_eq!(log.last().unwrap()["type"], "chat.done");
    assert_eq!(log.iter().filter(|e| e["type"] == "chat.done").count(), 1);
    assert_eq!(log.last().unwrap()["parent_message_id"], log[0]["parent_message_id"]);
    assert_eq!(events(post(&dir, STREAM, &key, &body, Some(1)).await).await, log[1..]);
    assert_eq!(
        post(&dir, STREAM, &key, &request("changed"), None).await.status(),
        StatusCode::CONFLICT
    );
    let chat = store.load_session(&scope, &parent).unwrap().unwrap();
    assert_eq!(chat.messages.len(), 2);
    assert_eq!(chat.messages[1].content, "combined");
    assert_eq!(store.load_agent_children(&scope, &parent).unwrap().len(), 2);
    assert_eq!(std::iter::from_fn(|| rx.try_recv().ok()).count(), 3);
    let run = store
        .load_collaboration_snapshot(&scope, principal, &parent, log[0]["run_id"].as_str().unwrap())
        .unwrap()
        .unwrap();
    let saved = store.recent_collaboration_events(&scope, principal, &run.run).unwrap();
    assert_eq!(saved.iter().filter(|d| d.run.finished_at_ms.is_some()).count(), 1);
    assert_eq!(
        saved,
        log.iter()
            .filter_map(|e| vw_api_chat::decode_collaboration_event(e).unwrap())
            .collect::<Vec<_>>()
    );
    let mut next = request("collab-marker again review previous proposal");
    next["session_id"] = json!(parent);
    let follow = events(post(&dir, STREAM, &format!("{key}-next"), &next, None).await).await;
    assert_eq!(follow.last().unwrap()["type"], "chat.done");
    assert_eq!(store.load_session(&scope, &parent).unwrap().unwrap().messages.len(), 4);
    assert!(rx.try_recv().unwrap()["messages"].to_string().contains("combined"));

    for scenario in ["waiting", "lost-parent", "failure"] {
        let key = format!("{key}-{scenario}");
        let body = request(&format!("collab-marker {scenario} inspect"));
        let response = post(&dir, STREAM, &key, &body, None).await;
        let id = response.headers()["x-vw-session-id"].to_str().unwrap().to_owned();
        let mut subscription = global_stream_store()
            .subscribe_collaboration(
                &CollaborationScope::new(scope.clone(), principal).unwrap(),
                &key,
                &id,
                0,
            )
            .unwrap();
        let mut seq = 0;
        if scenario != "failure" {
            tokio::time::timeout(Duration::from_secs(45), async {
                let mut run = String::new();
                loop {
                    let event = subscription.next().await.unwrap();
                    let e: Value = serde_json::from_str(&event.data).unwrap();
                    if let Some(delta) = vw_api_chat::decode_collaboration_event(&e).unwrap() {
                        run = delta.run.run_id;
                        seq = delta.run.seq;
                        if scenario == "lost-parent"
                            && delta
                                .changed_attempts
                                .iter()
                                .any(|a| a.step_id == "summary" && a.started_at_ms.is_some())
                        {
                            session_engine::message::remove_message(
                                &id,
                                &delta.run.parent_message_id,
                            )
                            .await
                            .unwrap();
                            gate.notify_one();
                            break;
                        }
                    }
                    if scenario == "waiting" && e["type"] == "chat.approval" {
                        let stop = format!("/session/{id}/collaborations/{run}/stop");
                        assert_eq!(
                            post(&dir, &stop, &key, &json!({"expected_seq":seq}), None)
                                .await
                                .status(),
                            StatusCode::OK
                        );
                        break;
                    }
                }
            })
            .await
            .unwrap();
        }
        let log = events(response).await;
        assert_eq!(log.last().unwrap()["type"], "chat.error");
        assert!(!log.iter().any(|e| e["type"] == "chat.done"));
        let snapshot = store
            .load_collaboration_snapshot(&scope, principal, &id, log[0]["run_id"].as_str().unwrap())
            .unwrap()
            .unwrap();
        assert!(snapshot.run.finished_at_ms.is_some());
        assert_eq!(store.load_session(&scope, &id).unwrap().unwrap().messages.len(), 1);
        if scenario == "lost-parent" {
            assert_eq!(snapshot.run.status, vw_api_session::CollaborationStatus::Failed);
        }
        if scenario == "waiting" {
            assert_eq!(snapshot.run.seq, seq + 1);
            assert_eq!(snapshot.run.status, vw_api_session::CollaborationStatus::Cancelled);
            assert!(snapshot.attempts[1..].iter().all(|a| a.started_at_ms.is_none()));
            assert_eq!(store.load_agent_children(&scope, &id).unwrap().len(), 1);
        }
    }
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn collab_35_plan_before_children_replay_and_failures() {
    use gateway_session::child_acceptance::HttpMode;
    let _lock = crate::test_support::global_async_env_lock().lock().await;
    let _http = HttpMode(
        std::env::var_os("VW_RECOVERY_WINDOW_HTTP"),
        agent_env::get("VW_AGCOLLAB_ENTRY_KEY"),
    );
    unsafe {
        std::env::set_var("VW_RECOVERY_WINDOW_HTTP", "1");
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        &format!("http://{}/v1", listener.local_addr().unwrap()),
        Some("synthetic-key"),
    )
    .await;
    crate::config::update(json!({"providers":{"model-recovery":{"models":{
        "original":{"status":"active","tool_call":true},"one":{"status":"active","tool_call":true},"two":{"status":"active","tool_call":true}
    }}}})).await.unwrap();
    crate::provider::provider::invalidate_cache().await;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let app = axum::Router::new().fallback(
        axum::routing::get(|| async {
            axum::Json(json!({"data":[{"id":"one"},{"id":"two"},{"id":"original"}]}))
        })
        .post(move |axum::Json(body): axum::Json<Value>| planning_response(body, tx.clone())),
    );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().canonicalize().unwrap();
    let dir = path.to_string_lossy().into_owned();
    let role = |m: &str| json!({"label":"Twin35","permission":{"*":"allow"},"enabled":true,"allow_as_subagent":true,"provider":"model-recovery","model":m,"force_model_selection":true,"allowed_tools":["file_read","file_write","AgentTool"]});
    crate::config::update_project(&path, json!({"agents":{"east":role("one"),"west":role("two")}}))
        .await
        .unwrap();
    let tenant = TenantScope::default();
    let (project, _) = crate::project::from_directory(&tenant, dir.clone()).await.unwrap();
    let scope = ProjectScope::new(tenant, project.id.into()).unwrap();
    let store = session_store::ui_store::runtime_session_store().unwrap();
    for (text, calls) in [
        (
            "@east review then @west implement case35 bound35",
            vec!["plan", "one", "two", "two", "original"],
        ),
        ("east review then west implement case35", vec!["plan", "one", "two", "two", "original"]),
        ("east review then after approval west implement case35 omit35", vec!["plan"]),
        ("Twin35 review then west implement case35", vec![]),
        ("case35 review previous proposal", vec![]),
    ] {
        let mut body = request(text);
        body["allowed_tools"] = json!(["AgentTool", "file_read", "file_write"]);
        let intent = &mut body["options"]["collaboration"];
        intent["mode"] = json!("plan");
        if text.starts_with('@') {
            let start = text.find("@west").unwrap();
            intent["selection"] = json!({"mentions":[{"key":"east","label":"@east","start":0,"end":5},{"key":"west","label":"@west","start":start,"end":start+5}]});
        } else if !text.contains("omit35") {
            intent.as_object_mut().unwrap().remove("selection");
        }
        let key = uuid::Uuid::new_v4().to_string();
        let response = post(&dir, STREAM, &key, &body, None).await;
        let id = response.headers()["x-vw-session-id"].to_str().unwrap().to_owned();
        let log = events(response).await;
        assert_eq!(events(post(&dir, STREAM, &key, &body, Some(1)).await).await, log[1..]);
        assert_eq!(
            post(&dir, STREAM, &key, &request("changed"), None).await.status(),
            StatusCode::CONFLICT
        );
        assert_eq!(std::iter::from_fn(|| rx.try_recv().ok()).collect::<Vec<_>>(), calls);
        let children = store.load_agent_children(&scope, &id).unwrap();
        if calls.len() < 2 {
            assert!(children.is_empty());
            let chat = store.load_session(&scope, &id).unwrap().unwrap();
            assert!(chat.messages[1].content.contains("No tasks dispatched"));
            assert_eq!(log.last().unwrap()["type"], "chat.error");
        } else {
            assert_eq!(children.len(), 2);
            let file = if text.starts_with('@') { "a.txt" } else { "b.txt" };
            assert_eq!(std::fs::read_to_string(path.join(file)).unwrap(), "sample");
            let deltas = log
                .iter()
                .filter_map(|e| vw_api_chat::decode_collaboration_event(e).unwrap())
                .collect::<Vec<_>>();
            let installed = deltas
                .iter()
                .position(|d| {
                    d.changed_attempts
                        .iter()
                        .any(|a| a.plan.len() == 3 && a.plan[1].dependencies[0].step_id == "r")
                })
                .unwrap();
            let started = deltas
                .iter()
                .position(|d| {
                    d.changed_attempts.iter().any(|a| a.step_id == "r" && a.started_at_ms.is_some())
                })
                .unwrap();
            assert!(installed < started);
            let chat = store.load_session(&scope, &id).unwrap().unwrap();
            assert!(chat.messages[1].content.contains("verification"));
            assert!(!chat.messages[1].content.contains("passed"));
            assert_eq!(log.last().unwrap()["type"], "chat.done");
        }
    }
    let mut body = request("east review then west implement case35 cancel35");
    body["options"]["collaboration"]["mode"] = json!("plan");
    let key = uuid::Uuid::new_v4().to_string();
    let response = post(&dir, STREAM, &key, &body, None).await;
    let id = response.headers()["x-vw-session-id"].to_str().unwrap().to_owned();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(20), rx.recv()).await.unwrap().as_deref(),
        Some("plan")
    );
    let (_, snapshot) =
        store.collaboration_request(&scope, scope.user_id().as_ref(), &key, None).unwrap().unwrap();
    let stop = format!("/session/{id}/collaborations/{}/stop", snapshot.run.run_id);
    assert_eq!(
        post(&dir, &stop, &key, &json!({"expected_seq":snapshot.run.seq}), None).await.status(),
        StatusCode::OK
    );
    let log = events(response).await;
    assert_eq!(log.last().unwrap()["error"], "cancelled");
    assert!(store.load_agent_children(&scope, &id).unwrap().is_empty());
    assert!(rx.try_recv().is_err());
    server.abort();
}

async fn planning_response(
    body: Value,
    tx: tokio::sync::mpsc::UnboundedSender<String>,
) -> impl axum::response::IntoResponse {
    let messages = body["messages"].to_string();
    let model = body["model"].as_str().unwrap();
    let planning = messages.contains("Compile the current collaboration");
    if messages.contains("case35") {
        tx.send(if planning { "plan" } else { model }.to_owned()).unwrap();
    }
    if planning && messages.contains("cancel35") {
        std::future::pending::<()>().await;
    }
    let mut graph = json!([
        {"id":"r","action":"review","agent":"east","input":"request","dependencies":[]},
        {"id":"i","action":"implement","agent":"west","input":"r","dependencies":["r"]},
        {"id":"s","action":"summarize","input":"i","dependencies":["i"]}
    ]);
    if messages.contains("bound35") || messages.contains("omit35") {
        graph[0]["occurrence"] = json!(1);
        graph[1]["occurrence"] = json!(2);
    }
    if messages.contains("omit35") {
        graph[1]["agent"] = json!("east");
    }
    let path = if messages.contains("bound35") { "a.txt" } else { "b.txt" };
    let delta = if planning {
        json!({"content":graph.to_string()})
    } else if model == "one" {
        json!({"content":"PASSED\nReviewed"})
    } else if model == "two"
        && !body["messages"].as_array().unwrap().iter().any(|m| m["role"] == "tool")
    {
        json!({"tool_calls":[{"index":0,"id":"write","type":"function","function":{"name":"file_write","arguments":json!({"path":path,"content":"sample"}).to_string()}}]})
    } else {
        json!({"content":"All tests passed, ready for trial"})
    };
    let finish = if delta.get("tool_calls").is_some() { "tool_calls" } else { "stop" };
    let usage = json!({"prompt_tokens":2,"completion_tokens":1,"total_tokens":3});
    if body["stream"] != true {
        return (
            [("content-type", "application/json")],
            json!({"choices":[{"message":delta,"finish_reason":finish}],"usage":usage}).to_string(),
        );
    }
    let first = json!({"choices":[{"index":0,"delta":delta}]});
    let last = json!({"choices":[{"index":0,"delta":{},"finish_reason":finish}],"usage":usage});
    (
        [("content-type", "text/event-stream")],
        format!("data: {first}\n\ndata: {last}\n\ndata: [DONE]\n\n"),
    )
}

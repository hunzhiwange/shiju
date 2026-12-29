use crate::gateway::api::handlers::session;
use axum::{
    Extension, Json, Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    response::Response,
};
use gateway_resumable_stream::{CollaborationScope, global_stream_store};
use gateway_session::child_acceptance::{HttpMode, create_collaboration_parent};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::sync::{Notify, mpsc};
use tower::ServiceExt;
use vw_api_session::CollaborationStatus as Status;
use vw_api_transport::{ProjectScope, TenantScope};

const STREAM: &str = "/chat/collaboration/stream";
const TASK: &str = "collab34-ordered";
const FACT: &str = "opal-74391";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Case {
    Deliver,
    Deny,
    Stop,
    Disable,
    Plain,
}

#[tokio::test(flavor = "multi_thread")]
async fn collab_34_ordered_write_and_replay() {
    exercise(Case::Deliver).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn collab_34_rejected_write() {
    exercise(Case::Deny).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn collab_34_stop_at_write_approval() {
    exercise(Case::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn collab_34_disabled_second_role() {
    exercise(Case::Disable).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn collab_34_plain_chat_without_dispatch() {
    exercise(Case::Plain).await;
}

// Each endpoint records its own identity independently of the model in the request.
async fn endpoint(
    name: &'static str,
    tx: mpsc::UnboundedSender<(&'static str, Value)>,
    gate: Arc<Notify>,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let app = Router::new().fallback(
        axum::routing::get(move || async move {
            Json(if name == "source" {
                json!({"data":[{"id":"one"},{"id":"original"}]})
            } else {
                json!({"data":[{"id":"two"}]})
            })
        })
        .post(move |Json(body): Json<Value>| {
            let gate = gate.clone();
            let tx = tx.clone();
            async move {
                let messages = body["messages"].to_string();
                if messages.contains(TASK) {
                    tx.send((name, body.clone())).unwrap();
                    if body["model"] == "one" {
                        gate.notified().await;
                    }
                }
                let after_tool = body["messages"].as_array().unwrap().iter().any(|m| m["role"] == "tool");
                let delta = match body["model"].as_str().unwrap() {
                    "one" => json!({"content":format!("PUBLIC: located\n{FACT}")}),
                    "two" if !after_tool && messages.contains(FACT) => {
                        let args = json!({"path":"delivery.txt","content":FACT});
                        json!({"tool_calls":[{"index":0,"id":"write34","type":"function",
                            "function":{"name":"file_write","arguments":args.to_string()}}]})
                    }
                    "two" => json!({"content":"PUBLIC: recorded\nreceipt-34"}),
                    _ => json!({"content":"final-34"}),
                };
                let finish = if delta.get("tool_calls").is_some() { "tool_calls" } else { "stop" };
                let usage = json!({"prompt_tokens":2,"completion_tokens":1,"total_tokens":3});
                if body["stream"] != true {
                    let result = json!({"choices":[{"message":delta,"finish_reason":finish}],"usage":usage});
                    return ([("content-type", "application/json")], result.to_string());
                }
                let first = json!({"choices":[{"index":0,"delta":delta}]});
                let last = json!({"choices":[{"index":0,"delta":{},"finish_reason":finish}],"usage":usage});
                ([("content-type","text/event-stream")],format!("data: {first}\n\ndata: {last}\n\ndata: [DONE]\n\n"))
            }
        }),
    );
    (url, tokio::spawn(async move { axum::serve(listener, app).await.unwrap() }))
}

struct Client {
    router: Router,
    dir: String,
    key: String,
}

impl Client {
    async fn post(&self, path: &str, body: &Value, replay: bool) -> Response {
        let mut req = Request::post(path)
            .header("content-type", "application/json")
            .header("x-directory", &self.dir)
            .header("x-vw-stream-request-id", &self.key);
        if replay {
            req = req.header("last-event-id", "1");
        }
        let response = self
            .router
            .clone()
            .oneshot(req.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        response
    }
}

async fn events(response: Response) -> Vec<Value> {
    let bytes = to_bytes(response.into_body(), 4 << 20).await.unwrap();
    std::str::from_utf8(&bytes)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .map(|data| serde_json::from_str(data).unwrap())
        .collect()
}

async fn exercise(case: Case) {
    let _lock = crate::test_support::global_async_env_lock().lock().await;
    let _http = HttpMode(
        std::env::var_os("VW_RECOVERY_WINDOW_HTTP"),
        agent_env::get("VW_AGCOLLAB_ENTRY_KEY"),
    );
    unsafe { std::env::set_var("VW_RECOVERY_WINDOW_HTTP", "1") };
    let gate = Arc::new(Notify::new());
    let (tx, mut calls) = mpsc::unbounded_channel();
    let (source, first) = endpoint("source", tx.clone(), gate.clone()).await;
    let (sink, second) = endpoint("sink", tx, gate.clone()).await;
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        &source,
        Some("synthetic-key"),
    )
    .await;
    let model = json!({"status":"active","tool_call":true});
    crate::config::update(json!({"providers":{
        "model-recovery":{"models":{"original":model,"one":model}},
        "delivery-local":{"api":sink,"env":["VW_MODEL_RECOVERY_TEST_KEY"],"models":{"two":model}}
    }}))
    .await
    .unwrap();
    crate::provider::provider::invalidate_cache().await;
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().canonicalize().unwrap();
    let output = path.join("delivery.txt");
    let role = |provider: &str, model: &str, tool: &str| {
        json!({
            "label":"Twin","enabled":true,"allow_as_subagent":true,
            "provider":provider,"model":model,"force_model_selection":true,
            "allowed_tools":[tool],"permission":{"*":"allow","file_write":"ask"}
        })
    };
    crate::config::update_project(
        &path,
        json!({"agents":{
            "source34":role("model-recovery","one","file_read"),
            "sink34":role("delivery-local","two","file_write")
        }}),
    )
    .await
    .unwrap();
    let client = Client {
        router: session::router()
            .with_state(session::test_state())
            .layer(Extension(TenantScope::default())),
        dir: path.to_string_lossy().into_owned(),
        key: uuid::Uuid::new_v4().to_string(),
    };
    let parent = create_collaboration_parent::<crate::session::session_io::NativeSessionIo>(
        client.dir.clone(),
    )
    .await;
    let scope = ProjectScope::new(TenantScope::default(), parent.project_id.into()).unwrap();
    let principal = scope.user_id().as_ref();
    let store = session_store::ui_store::runtime_session_store().unwrap();
    let mut body = json!({"session_id":parent.id,"model":"model-recovery/original","agent":"main",
        "messages":[{"role":"user","content":TASK}],"allowed_tools":["AgentTool","file_read","file_write"]});
    let dispatch = async {
        if case == Case::Plain {
            return events(client.post("/chat/stream", &body, false).await).await;
        }
        let catalog = client
            .router
            .clone()
            .oneshot(
                Request::get(format!(
                    "/chat/collaboration/agents?session_id={}&model=model-recovery%2Foriginal",
                    parent.id
                ))
                .header("x-directory", client.dir.as_str())
                .body(Body::empty())
                .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(catalog.status(), StatusCode::OK);
        let catalog: vw_api_session::CollaborationCatalog =
            serde_json::from_slice(&to_bytes(catalog.into_body(), 1 << 20).await.unwrap()).unwrap();
        for key in ["source34", "sink34"] {
            let row = catalog.agents.iter().find(|a| a.key == key).unwrap();
            assert_eq!(row.display_name, "Twin");
            assert!(row.unavailable_reason.is_none());
        }
        body["options"] = json!({"collaboration":{"mode":"direct","body":TASK,"selection":{"keys":["source34","sink34"]}}});
        let response = client.post(STREAM, &body, false).await;
        assert_eq!(response.headers()["x-vw-session-id"], parent.id.as_str());
        let (endpoint, request) = calls.recv().await.unwrap();
        assert_eq!(endpoint, "source");
        assert_eq!(request["model"], "one");
        assert!(!request["messages"].to_string().contains(FACT));
        assert!(
            !request["tools"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["function"]["name"] == "file_write")
        );
        if case == Case::Disable {
            crate::config::update_project(&path, json!({"agents":{"sink34":{"enabled":false}}}))
                .await
                .unwrap();
        }
        gate.notify_one();
        if case != Case::Disable {
            let mut subscription = global_stream_store()
                .subscribe_collaboration(
                    &CollaborationScope::new(scope.clone(), principal).unwrap(),
                    &client.key,
                    &parent.id,
                    0,
                )
                .unwrap();
            let mut run = None;
            loop {
                let event: Value =
                    serde_json::from_str(&subscription.next().await.unwrap().data).unwrap();
                if let Some(delta) = vw_api_chat::decode_collaboration_event(&event).unwrap() {
                    run = Some(delta.run);
                }
                assert_ne!(event["type"], "chat.error");
                if event["type"] != "chat.approval" {
                    continue;
                }
                assert!(!output.exists());
                let run = run.as_ref().unwrap();
                assert_eq!(run.request_id, client.key);
                let child = event["session_id"].as_str().unwrap();
                let pending = store
                    .load_collaboration_snapshot(&scope, principal, &parent.id, &run.run_id)
                    .unwrap()
                    .unwrap();
                assert_eq!(pending.attempts[1].child_session_id.as_deref(), Some(child));
                assert_eq!(pending.attempts[1].status, Status::Running);
                if case == Case::Stop {
                    let stop = format!("/session/{}/collaborations/{}/stop", parent.id, run.run_id);
                    client.post(&stop, &json!({"expected_seq":run.seq}), false).await;
                } else {
                    let mut answered = false;
                    for manager in crate::gateway::approval_state::approval_managers_for_tenant(
                        &TenantScope::default(),
                    ) {
                        if let Some(req) = manager
                            .list_non_cli_pending_requests(None, None, Some(child))
                            .into_iter()
                            .find(|r| event["request_id"] == r.request_id)
                        {
                            assert_eq!(req.tool_name, "file_write");
                            manager
                                .reply_to_non_cli_pending_once(&req, case == Case::Deliver)
                                .unwrap();
                            answered = true;
                            break;
                        }
                    }
                    assert!(answered);
                }
                break;
            }
        }
        let log = events(response).await;
        if case == Case::Deliver {
            assert_eq!(events(client.post(STREAM, &body, true).await).await, log[1..]);
        }
        log
    };
    let log = tokio::time::timeout(Duration::from_secs(60), dispatch)
        .await
        .expect("direct dispatch timed out");
    first.abort();
    second.abort();
    let requests: Vec<_> = std::iter::from_fn(|| calls.try_recv().ok()).collect();
    let children = store.load_agent_children(&scope, &parent.id).unwrap();
    if case == Case::Plain {
        assert_eq!(log.last().unwrap()["type"], "chat.done");
        assert!(!log.iter().any(|e| e["type"] == "chat.collaboration"));
        assert!(children.is_empty() && !output.exists());
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].0, "source");
        assert_eq!(requests[0].1["model"], "original");
        return;
    }
    assert_eq!(log[0]["parent_session_id"], parent.id);
    assert_eq!(log[0]["request_id"], client.key);
    let snapshot = store
        .load_collaboration_snapshot(
            &scope,
            principal,
            &parent.id,
            log[0]["run_id"].as_str().unwrap(),
        )
        .unwrap()
        .unwrap();
    let saved = store.recent_collaboration_events(&scope, principal, &snapshot.run).unwrap();
    assert_eq!(
        saved,
        log.iter()
            .filter_map(|e| vw_api_chat::decode_collaboration_event(e).unwrap())
            .collect::<Vec<_>>()
    );
    assert_eq!(saved.iter().filter(|d| d.run.finished_at_ms.is_some()).count(), 1);
    assert_eq!(saved.last().unwrap().run, snapshot.run);
    let chat = store.load_session(&scope, &parent.id).unwrap().unwrap();
    assert_eq!(chat.messages[0].content, TASK);
    assert_eq!(chat.message_ids[0].as_deref(), Some(snapshot.run.parent_message_id.as_str()));
    let [source, sink, summary] = snapshot.attempts.as_slice() else {
        panic!("expected two delegates and one summary")
    };
    assert_eq!(source.status, Status::Succeeded);
    assert_eq!(source.summary, "located");
    assert_eq!(source.agent_key, "source34");
    assert_eq!(sink.agent_key, "sink34");
    if case != Case::Deliver {
        assert_eq!(log.last().unwrap()["type"], "chat.error");
        assert!(!log.iter().any(|e| e["type"] == "chat.done"));
        assert!(!output.exists());
        assert_eq!(chat.messages.len(), 1);
        assert!(summary.started_at_ms.is_none());
        if case == Case::Stop {
            assert_eq!(snapshot.run.status, Status::Cancelled);
        } else {
            assert_eq!(snapshot.run.error, Some(vw_api_session::CollaborationError::Denied));
        }
        if case == Case::Disable {
            assert!(requests.is_empty() && sink.child_session_id.is_none());
            assert_eq!(children.len(), 1);
        } else {
            assert_eq!(children.len(), 2);
            assert!(
                !requests.is_empty()
                    && requests.iter().all(|(name, b)| *name == "sink" && b["model"] == "two")
            );
        }
        return;
    }
    assert_eq!(requests.len(), 3);
    let writer = &requests[0].1;
    assert_eq!(writer["messages"].to_string().matches(FACT).count(), 1);
    assert!(
        writer["tools"].as_array().unwrap().iter().any(|t| t["function"]["name"] == "file_write")
    );
    for (endpoint, request) in &requests[..2] {
        assert_eq!(*endpoint, "sink");
        assert_eq!(request["model"], "two");
    }
    assert!(
        requests[1].1["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["role"] == "tool" && m["tool_call_id"] == "write34")
    );
    let (endpoint, final_request) = &requests[2];
    assert_eq!(*endpoint, "source");
    assert_eq!(final_request["model"], "original");
    assert!(final_request["tools"].as_array().is_none_or(Vec::is_empty));
    for report in [FACT, "receipt-34"] {
        assert_eq!(final_request["messages"].to_string().matches(report).count(), 1);
    }
    assert_eq!(std::fs::read_to_string(output).unwrap(), FACT);
    assert_eq!(children.len(), 2);
    assert_ne!(source.child_session_id, sink.child_session_id);
    assert_eq!(sink.summary, "recorded");
    for (attempt, model, report) in
        [(source, "model-recovery/one", FACT), (sink, "delivery-local/two", "receipt-34")]
    {
        assert_eq!(attempt.status, Status::Succeeded);
        assert_eq!(attempt.requested_model.as_deref(), Some(model));
        assert_eq!(attempt.actual_model.as_deref(), Some(model));
        let id = attempt.child_session_id.clone().unwrap();
        let child = store.load_agent_session(&scope, &id).unwrap().unwrap();
        assert_eq!(child.parent_id.as_deref(), Some(parent.id.as_str()));
        let history = crate::project::instance::provide(client.dir.clone(), None, move || {
            Box::pin(async move { session_engine::message::messages(&id, None).await })
        })
        .await
        .unwrap()
        .unwrap();
        assert!(history.iter().any(|m| serde_json::to_string(&m.parts).unwrap().contains(report)));
        assert!(!attempt.evidence_refs.is_empty());
    }
    assert_eq!(snapshot.run.status, Status::Succeeded);
    assert_eq!(snapshot.run.summary, "final-34");
    assert_eq!(summary.summary, "final-34");
    assert_eq!(chat.messages.len(), 2);
    assert_eq!(chat.messages[1].content, "final-34");
    assert_eq!(chat.message_ids[1].as_deref(), log.last().unwrap()["message_id"].as_str());
    assert_eq!(summary.evidence_refs, vec![chat.message_ids[1].clone().unwrap()]);
    assert_eq!(log.iter().filter(|e| e["type"] == "chat.done").count(), 1);
    assert_eq!(log.last().unwrap()["parent_message_id"], snapshot.run.parent_message_id);
    assert_eq!(log.last().unwrap()["type"], "chat.done");
}

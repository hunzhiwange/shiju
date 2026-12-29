use super::*;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;
use vw_api_session::{CollaborationSelection, CollaborationStatus as Status};
#[tokio::test(flavor = "multi_thread")]
async fn collab_19_real_children_and_tool_free_summary() {
    use crate::session::session_io::NativeSessionIo;
    use gateway_session::child_acceptance::{HttpMode, create_collaboration_parent};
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
    let app = axum::Router::new().fallback(
        axum::routing::get(|| async {
            axum::Json(json!({"data":[{"id":"one"},{"id":"two"},{"id":"original"}]}))
        })
        .post(move |axum::Json(body): axum::Json<Value>| scripted(body, tx.clone())),
    );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().canonicalize().unwrap();
    let dir = path.to_string_lossy().into_owned();
    let role = |model: &str| {
        json!({
            "permission":{"*":"allow","file_read":"ask"},
            "enabled":true,"allow_as_subagent":true,
            "provider":"model-recovery","model":model,"force_model_selection":model!="original",
            "allowed_tools":["file_read","file_write","bash","AgentTool","tool_search"]
        })
    };
    crate::config::update_project(
        &path,
        json!({"agents":{"east":role("one"),"west":role("two"),"other":role("original")}}),
    )
    .await
    .unwrap();
    let parent = create_collaboration_parent::<NativeSessionIo>(dir.clone()).await;
    let scope = vw_api_transport::ProjectScope::new(
        TenantScope::default(),
        parent.project_id.clone().into(),
    )
    .unwrap();
    let store = session_store::ui_store::runtime_session_store().unwrap();
    let principal = scope.user_id().as_ref();
    std::fs::write(path.join("sample"), "sample").unwrap();
    for scenario in ["normal", "failure", "revision", "waiting"] {
        let before = store.load_agent_children(&scope, &parent.id).unwrap().len();
        let body = format!("collab-marker {scenario} inspect in order");
        let token = CancellationToken::new();
        let context = ToolUseContext::new(&parent.id, Some(dir.clone()))
            .with_agent_name("main")
            .with_provider("model-recovery")
            .with_model("original")
            .with_message_id(scenario)
            .with_messages_view(vec![model_types::ChatMessage::user("visible-snapshot")])
            .with_tool_exposure_snapshot(["AgentTool", "file_read"].map(str::to_owned))
            .with_abort_token(token.clone());
        let events = Arc::new(Mutex::new(Vec::new()));
        let observed = events.clone();
        let (prompt, mut pending) = tokio::sync::mpsc::unbounded_channel();
        let req = Request {
            scope: scope.clone(),
            request_id: scenario.into(),
            owner: "test".into(),
            run_id: scenario.into(),
            fingerprint: scenario.into(),
            new_parent: false,
        };
        let turn = DirectTurn {
            parent: Arc::new(context),
            intent: CollaborationIntent {
                body,
                mode: Mode::Direct,
                selection: Some(CollaborationSelection::Keys(vec!["east".into(), "west".into()])),
            },
            allowed_tools: None,
            publish: Arc::new(move |d| observed.lock().unwrap().push(d)),
            approval: Arc::new(move |child, id| prompt.send((child, id)).unwrap()),
        };
        let result = tokio::time::timeout(std::time::Duration::from_secs(45), async {
            let task = run_direct(req, turn, None);
            tokio::pin!(task);
            if scenario == "waiting" {
                let child = tokio::select! {
                    prompt = pending.recv() => prompt.unwrap().0,
                    _ = &mut task => panic!("finished without approval"),
                };
                let log = events.lock().unwrap();
                let attempts = log.iter().flat_map(|e| &e.changed_attempts);
                assert!(attempts.clone().any(|a| a.child_session_id.as_ref() == Some(&child)));
                assert!(
                    !attempts
                        .into_iter()
                        .any(|a| a.agent_key == "west" && a.started_at_ms.is_some())
                );
                token.cancel();
            }
            task.await
        })
        .await
        .unwrap();
        assert_eq!(
            store.load_agent_children(&scope, &parent.id).unwrap().len() - before,
            if scenario == "normal" { 2 } else { 1 }
        );
        let calls = std::iter::from_fn(|| rx.try_recv().ok()).collect::<Vec<_>>();
        if scenario == "normal" {
            let DirectResult::Draft { run, text, usage } = result.unwrap() else {
                panic!("unexpected replay")
            };
            assert_eq!(text, "combined");
            assert!(usage.input_tokens > 0);
            assert_eq!(
                calls.iter().map(|b| b["model"].as_str().unwrap()).collect::<Vec<_>>(),
                ["one", "two", "original"]
            );
            assert_eq!(calls[1]["messages"].to_string().matches("fact-east-134").count(), 1);
            for fact in ["fact-east-134", "fact-west-975"] {
                assert_eq!(calls[2]["messages"].to_string().matches(fact).count(), 1);
            }
            assert!(calls[2]["tools"].as_array().is_none_or(Vec::is_empty));
            assert_eq!(run.snapshot().run.status, Status::Running);
            assert_ne!(
                run.snapshot().attempts[0].child_session_id,
                run.snapshot().attempts[1].child_session_id
            );
            for a in &run.snapshot().attempts[..2] {
                let child = store
                    .load_agent_session(&scope, a.child_session_id.as_ref().unwrap())
                    .unwrap()
                    .unwrap();
                assert_eq!(child.parent_id.as_deref(), Some(parent.id.as_str()));
                assert!(!a.evidence_refs.is_empty());
            }
            run.finish("assistant".into(), &text).await.unwrap();
        } else {
            assert!(result.is_err());
            assert!(!calls.is_empty() && calls.iter().all(|b| b["model"] == "one"));
        }
        let log = events.lock().unwrap();
        let last = log.last().unwrap();
        assert_eq!(
            last.run.status,
            match scenario {
                "normal" => Status::Succeeded,
                "waiting" => Status::Cancelled,
                "revision" => Status::Blocked,
                _ => Status::Failed,
            }
        );
        if scenario != "normal" {
            assert!(last.changed_attempts.iter().any(|a| a.agent_key == "west"
                && a.child_session_id.is_none()
                && a.started_at_ms.is_none()));
        }
        assert_eq!(
            store.recent_collaboration_events(&scope, principal, &last.run).unwrap().as_slice(),
            log.as_slice()
        );
    }
    server.abort();
}

pub(crate) async fn scripted(
    body: Value,
    tx: tokio::sync::mpsc::UnboundedSender<Value>,
) -> impl axum::response::IntoResponse {
    let content = if body["messages"].to_string().contains("collab-marker revision") {
        "CHANGES_REQUESTED"
    } else {
        match body["model"].as_str().unwrap() {
            "one" => "fact-east-134",
            "two" => "fact-west-975",
            _ => "combined",
        }
    };
    if body["messages"].to_string().contains("collab-marker") {
        tx.send(body.clone()).unwrap();
    }
    let messages = body["messages"].to_string();
    let tool = if body["messages"].as_array().unwrap().iter().any(|m| m["role"] == "tool") {
        None
    } else if messages.contains("collab-marker waiting") {
        Some("file_read")
    } else if messages.contains("collab-marker failure") {
        Some("file_write")
    } else {
        None
    };
    let delta = if let Some(name) = tool {
        json!({"tool_calls":[{"index":0,"id":"attempt","type":"function","function":{"name":name,"arguments":json!({"path":"sample"}).to_string()}}]})
    } else {
        json!({"content":content})
    };
    let finish = if tool.is_some() { "tool_calls" } else { "stop" };
    if body["stream"] != true {
        return ([("content-type","application/json")],json!({"choices":[{"message":delta,"finish_reason":finish}],"usage":{"prompt_tokens":2,"completion_tokens":1,"total_tokens":3}}).to_string());
    }
    let first = json!({"choices":[{"index":0,"delta":delta}]});
    let last = json!({"choices":[{"index":0,"delta":{},"finish_reason":finish}],"usage":{"prompt_tokens":2,"completion_tokens":1,"total_tokens":3}});
    (
        [("content-type", "text/event-stream")],
        format!("data: {first}\n\ndata: {last}\n\ndata: [DONE]\n\n"),
    )
}

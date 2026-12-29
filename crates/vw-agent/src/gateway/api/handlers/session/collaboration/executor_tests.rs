use super::*;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn collab_13_claims_cannot_clear_denials_or_prove_verification() {
    let mut trace = Trace::default();
    trace.turns.push(Turn { number: 1, message_id: Some("assistant".into()), models: vec![] });
    trace.observe(&StreamEvent::Delta("verified, everything passed".into()), &[]);
    let calls = ["file_write", "AgentTool", "bash", "tool_search", "mcp__unknown", "skill"]
        .into_iter()
        .map(|name| model_types::ToolCall {
            kind: Default::default(),
            namespace: None,
            id: name.into(),
            name: name.into(),
            arguments: "{}".into(),
        })
        .collect();
    trace.observe(&StreamEvent::ModelToolCalls(calls), &[]);
    trace.observe(
        &StreamEvent::Tool(session_port::ToolEvent {
            kind: ToolEventKind::Complete,
            call_id: "file_write".into(),
            name: "file_write".into(),
            status: ToolCallStatus::Denied,
            occurred_ms: 0,
            payload: Value::Null,
        }),
        &[],
    );
    assert_eq!(trace.denied(), 6);
    assert_eq!(trace.failure(), Some(Error::Denied));
    assert_eq!(trace.verification(), session_engine::collaboration::state::Verdict::Failed);
}

async fn scripted_model(
    body: Value,
    tx: mpsc::UnboundedSender<Value>,
) -> impl axum::response::IntoResponse {
    let messages = &body["messages"];
    let text = messages.to_string();
    let review = text.contains("review-attempt");
    let implement = text.contains("implement-attempt");
    let call =
        (review || implement) && !messages.as_array().unwrap().iter().any(|m| m["role"] == "tool");
    let stream = body["stream"] == true;
    if text.contains("-attempt") {
        tx.send(body).unwrap();
    }
    if text.contains("stop-attempt") {
        std::future::pending::<()>().await;
    }
    let path = if review { "blocked" } else { "approved" };
    let delta = if call {
        json!({"tool_calls":[{"index":0,"id":"write","type":"function","function":{
            "name":"file_write","arguments":json!({"path":path,"content":"sample"}).to_string()
        }}]})
    } else {
        json!({"content":"visible report"})
    };
    let finish = if call { "tool_calls" } else { "stop" };
    let usage = json!({"prompt_tokens":1,"completion_tokens":1,"total_tokens":2});
    if !stream {
        let result = json!({"id":"fixture","choices":[{"index":0,"message":delta,"finish_reason":finish}],"usage":usage});
        return ([("content-type", "application/json")], result.to_string());
    }
    let first = json!({"choices":[{"index":0,"delta":delta}]});
    let last = json!({"choices":[{"index":0,"delta":{},"finish_reason":finish}],"usage":usage});
    (
        [("content-type", "text/event-stream")],
        format!("data: {first}\n\ndata: {last}\n\ndata: [DONE]\n\n"),
    )
}

#[test]
fn collab_13_path_denial_and_approval_survive_child_allow() {
    use permission_types::Action;
    let rules = [json!({"file_write":{"private/*":"deny","review/*":"ask"}}), json!({"*":"allow"})]
        .map(|value| permission_runtime::next::from_config(&value));
    let parent = restrict(ToolUseContext::new("parent", None), &rules).unwrap();
    assert_eq!(parent.native_permission_action("file_write", &[], "private/a"), Action::Deny);
    assert_eq!(parent.native_permission_action("file_write", &[], "review/a"), Action::Ask);
}

#[tokio::test(flavor = "multi_thread")]
async fn collab_13_real_child_models_review_implementation_disable_and_stop() {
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
        .post(move |axum::Json(body): axum::Json<Value>| scripted_model(body, tx.clone())),
    );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().canonicalize().unwrap();
    let dir = path.to_string_lossy().into_owned();
    let role = |model: &str| {
        json!({
            "permission":{"*":"allow","file_write":"ask"},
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
    let count = Arc::new(AtomicUsize::new(0));
    let approved = Arc::new(AtomicUsize::new(0));
    let step = |key: &str, phase, prompt: &str, token| {
        let count = count.clone();
        let approved = approved.clone();
        let context = ToolUseContext::new(&parent.id, Some(dir.clone()))
            .with_agent_name("main")
            .with_provider("model-recovery")
            .with_model("original")
            .with_messages_view(vec![model_types::ChatMessage::user("visible-snapshot")])
            .with_tool_exposure_snapshot(
                ["AgentTool", "file_read", "file_write", "bash", "tool_search"].map(str::to_owned),
            )
            .with_abort_token(token);
        execute(Step {
            parent: Arc::new(context),
            agent: key.into(),
            phase,
            prompt: prompt.into(),
            expected_model: None,
            allowed_tools: None,
            notify: Arc::new(move |event| match event {
                Notice::Created(child) => {
                    assert!(!child.is_empty());
                    count.fetch_add(1, Ordering::SeqCst);
                }
                Notice::Approval { child_id, request_id } => {
                    assert_eq!(phase, Phase::Implement);
                    for manager in crate::gateway::approval_state::approval_managers_for_tenant(
                        &TenantScope::default(),
                    ) {
                        if let Some(request) = manager
                            .list_non_cli_pending_requests(None, None, Some(&child_id))
                            .into_iter()
                            .find(|p| p.request_id == request_id)
                        {
                            assert_eq!(request.tool_name, "file_write");
                            manager.reply_to_non_cli_pending_once(&request, true).unwrap();
                            approved.fetch_add(1, Ordering::SeqCst);
                            return;
                        }
                    }
                    panic!("missing scoped approval")
                }
            }),
        })
    };
    for (key, model, phase, prompt) in [
        ("east", "one", Phase::Review, "review-attempt"),
        ("west", "two", Phase::Implement, "implement-attempt"),
        ("other", "original", Phase::Delegate, "inherit-attempt"),
    ] {
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            step(key, phase, prompt, CancellationToken::new()),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(result.requested_model, format!("model-recovery/{model}"));
        let request = rx.try_recv().unwrap();
        assert_eq!(request["model"], model);
        assert!(request["messages"].to_string().contains("visible-snapshot"));
        let tools = request["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["function"]["name"].as_str())
            .collect::<Vec<_>>();
        assert!(!tools.contains(&"bash") && !tools.contains(&"AgentTool"));
        assert_eq!(tools.contains(&"file_write"), phase == Phase::Implement);
        while rx.try_recv().is_ok() {}
        if phase == Phase::Review {
            assert_eq!(result.error, Some(Error::Denied));
            assert_eq!(result.trace.denied(), 1);
            assert!(!path.join("blocked").exists());
        } else {
            assert_eq!(result.error, None);
            assert_eq!(result.answer.as_deref(), Some("visible report"));
            assert!(!result.trace.turns.is_empty());
            for turn in &result.trace.turns {
                assert!(turn.number > 0);
                assert!(
                    turn.models.iter().all(|(_, id)| id.as_ref() == Some(&result.requested_model))
                );
            }
        }
        if phase == Phase::Implement {
            assert_eq!(approved.load(Ordering::SeqCst), 1);
            assert_eq!(std::fs::read_to_string(path.join("approved")).unwrap(), "sample");
            assert!(result.trace.calls.values().any(|s| *s == ToolCallStatus::Completed));
        }
        let child = result.child_id.clone();
        let history = crate::project::instance::provide(dir.clone(), None, move || {
            Box::pin(async move { session_engine::message::messages(&child, None).await })
        })
        .await
        .unwrap()
        .unwrap();
        assert!(!history.is_empty());
        eprintln!(
            "parent={} child={} model={} denied={} terminal={:?} messages={}",
            parent.id,
            result.child_id,
            model,
            result.trace.denied(),
            result.terminal,
            history.len()
        );
    }
    crate::config::update_project(&path, json!({"agents":{"east":{"enabled":false}}}))
        .await
        .unwrap();
    assert!(step("east", Phase::Review, "disabled", CancellationToken::new()).await.is_err());
    assert_eq!(count.load(Ordering::SeqCst), 3);
    let token = CancellationToken::new();
    let run = step("west", Phase::Implement, "stop-attempt", token.clone());
    let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(30), async {
        tokio::join!(run, async {
            rx.recv().await.unwrap();
            token.cancel();
        })
    })
    .await
    .unwrap();
    assert_eq!(result.unwrap().terminal, Some(ChildAgentTerminalState::Cancelled));
    server.abort();
}

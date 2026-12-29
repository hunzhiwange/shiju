use super::*;
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use vw_api_session::{CollaborationMode, CollaborationModelSource};

const GRAPH: &str = r#"[{"id":"r","action":"review","agent":"reviewer","input":"proposal","dependencies":[]},
{"id":"i","action":"implement","agent":"coder","input":"r","dependencies":["r"]},
{"id":"s","action":"summarize","input":"i","dependencies":["i"]}]"#;

#[tokio::test(flavor = "multi_thread")]
async fn collab_20_parent_http_no_tools_repair_and_fail_closed() {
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
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let routes = axum::routing::get(|| async { axum::Json(json!({"data":[{"id":"original"}]})) })
        .post(move |axum::Json(body): axum::Json<Value>| scripted(body, tx.clone()));
    let app = axum::Router::new().fallback(routes);
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    for (case, expected, calls) in [
        ("valid", Ok(3), 1),
        ("repair", Ok(3), 2),
        ("broken", Err(Error::InvalidInput), 2),
        ("inject", Err(Error::InvalidInput), 1),
        ("order", Err(Error::InvalidInput), 1),
        ("refuse", Err(Error::Ambiguous), 1),
        ("length", Err(Error::BudgetExceeded), 1),
        ("tool", Err(Error::Denied), 1),
        ("missing", Err(Error::MissingContext), 0),
        ("cancel", Err(Error::Cancelled), 0),
        ("pending", Err(Error::Cancelled), 0),
    ] {
        let token = CancellationToken::new();
        if case == "cancel" {
            token.cancel();
        }
        let catalog = ["reviewer", "coder", "intruder"]
            .into_iter()
            .map(|k| CollaborationAgent {
                key: k.into(),
                display_name: k.into(),
                runtime: "native".into(),
                effective_model: Some("model-recovery/child".into()),
                model_source: CollaborationModelSource::Forced,
                unavailable_reason: None,
            })
            .collect();
        let intent = CollaborationIntent {
            body: format!("{case}-case 先审查上文方案再实现"),
            mode: CollaborationMode::Plan,
            selection: None,
        };
        let mut usage = vec![];
        let parent = ToolUseContext::new("planning-parent", None)
            .with_provider("model-recovery")
            .with_model("original")
            .with_abort_token(token.clone());
        let call = plan(
            &parent,
            &intent,
            catalog,
            (case != "missing").then_some(("sample", 1)),
            2,
            &mut usage,
        );
        let result = if case == "pending" {
            let (result, ()) = tokio::join!(call, async {
                let sent = tokio::time::timeout(std::time::Duration::from_secs(10), rx.recv())
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(sent["model"], "original");
                token.cancel();
            });
            result
        } else {
            call.await
        };
        assert_eq!(result.map(|p| p.nodes().len()), expected, "{case}");
        assert_eq!(usage.len(), calls, "{case}");
        for _ in 0..calls {
            let body = rx.try_recv().unwrap();
            assert_eq!(body["model"], "original");
            assert!(body["tools"].is_null() || body["tools"] == json!([]));
            assert!(!body["messages"].to_string().contains("intruder"));
        }
        assert!(rx.try_recv().is_err());
    }
    server.abort();
}

async fn scripted(
    body: Value,
    tx: tokio::sync::mpsc::UnboundedSender<Value>,
) -> impl axum::response::IntoResponse {
    let prompt = body["messages"].to_string();
    let stream = body["stream"] == true;
    tx.send(body).unwrap();
    if prompt.contains("pending-case") {
        std::future::pending::<()>().await;
    }
    let mut finish = "stop";
    let content = if prompt.contains("inject-case") {
        GRAPH.replace("\"coder\"", "\"intruder\"")
    } else if prompt.contains("order-case") {
        GRAPH.replace("\"review\"", "\"implement\"")
    } else if prompt.contains("length-case") {
        finish = "length";
        GRAPH.into()
    } else if prompt.contains("refuse-case") {
        "null".into()
    } else if prompt.contains("broken-case")
        || (prompt.contains("repair-case") && !prompt.contains("FORMAT_RETRY"))
    {
        "[".into()
    } else {
        GRAPH.into()
    };
    let delta = if prompt.contains("tool-case") {
        finish = "tool_calls";
        json!({"tool_calls":[{"index":0,"id":"bad","type":"function","function":{"name":"AgentTool","arguments":"{}"}}]})
    } else {
        json!({"content":content})
    };
    if !stream {
        let response = json!({"id":"planner","choices":[{"index":0,"message":delta,"finish_reason":finish}],"usage":{"prompt_tokens":2,"completion_tokens":1,"total_tokens":3}});
        return ([("content-type", "application/json")], response.to_string());
    }
    let first = json!({"choices":[{"index":0,"delta":delta}]});
    let last = json!({"choices":[{"index":0,"delta":{},"finish_reason":finish}],"usage":{"prompt_tokens":2,"completion_tokens":1,"total_tokens":3}});
    (
        [("content-type", "text/event-stream")],
        format!("data: {first}\n\ndata: {last}\n\ndata: [DONE]\n\n"),
    )
}

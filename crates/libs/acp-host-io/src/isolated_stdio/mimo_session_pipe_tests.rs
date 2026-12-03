use super::*;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

fn no_tools() -> Option<fn(MimoToolCall) -> std::future::Ready<Result<Value, ()>>> {
    None
}

async fn rpc(pipe: &mut BufReader<tokio::io::DuplexStream>, id: u64, params: Value) -> Value {
    let request = json!({"jsonrpc":"2.0", "id":id, "method":METHOD, "params":params});
    pipe.get_mut().write_all(format!("{request}\n").as_bytes()).await.unwrap();
    let mut response = String::new();
    pipe.read_line(&mut response).await.unwrap();
    serde_json::from_str(&response).unwrap()
}

#[tokio::test]
async fn windows_mimo_pipe_bootstraps_once_then_forwards_bound_stream_bytes() {
    let (agent, host) = tokio::io::duplex(4096);
    let configuration = json!({"model":"shiju-session/exact", "permission":{"*":"deny"}});
    let expected = configuration.clone();
    let served = tokio::spawn(serve_mimo_session_pipe(host, |value| async move {
        match value["op"].as_str() {
            Some("open") => Ok(json!({"stream":3})),
            Some("read") => Ok(json!({"data":[228,184,173]})),
            Some("close") => Ok(json!({"closed":true})),
            _ => panic!("unexpected model operation"),
        }
    }, configuration, no_tools(), std::future::pending()));
    let mut agent = BufReader::new(agent);
    assert_eq!(rpc(&mut agent, 1, json!({"op":"configure"})).await["result"], expected);
    assert_eq!(rpc(&mut agent, 2, json!({"op":"open","request":{"stream":true}})).await["result"]["stream"], 3);
    assert_eq!(rpc(&mut agent, 3, json!({"op":"read","stream":3})).await["result"]["data"], json!([228,184,173]));
    assert_eq!(rpc(&mut agent, 4, json!({"op":"close","stream":3})).await["result"]["closed"], true);
    drop(agent);
    served.await.unwrap().unwrap();
}

#[tokio::test]
async fn windows_mimo_pipe_rejects_reconfiguration_target_override_and_unknown_methods() {
    for request in [
        json!({"jsonrpc":"2.0","id":2,"method":METHOD,"params":{"op":"configure"}}),
        json!({"jsonrpc":"2.0","id":1,"method":METHOD,"params":{"op":"close","stream":1}}),
        json!({"jsonrpc":"2.0","id":2,"method":METHOD,"params":{"op":"open","request":{"url":"https://other.invalid"}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"mcp/tools/call","params":{"op":"read","stream":1}}),
        json!({"jsonrpc":"2.0","id":2,"method":METHOD,"params":{"op":"fs/read","path":"C:/host"}}),
    ] {
        let (agent, host) = tokio::io::duplex(4096);
        let served = tokio::spawn(serve_mimo_session_pipe(host, |_| async {
            panic!("invalid input reached model dispatch")
        }, json!({}), no_tools(), std::future::pending()));
        let mut agent = BufReader::new(agent);
        rpc(&mut agent, 1, json!({"op":"configure"})).await;
        agent.get_mut().write_all(format!("{request}\n").as_bytes()).await.unwrap();
        assert!(served.await.unwrap().is_err());
    }
}

#[tokio::test]
async fn windows_mimo_pipe_revokes_pending_model_without_detached_work() {
    let (agent, host) = tokio::io::duplex(4096);
    let (revoke, revoked) = tokio::sync::oneshot::channel();
    let (started, observed) = tokio::sync::oneshot::channel();
    let (guard, dropped) = tokio::sync::oneshot::channel::<()>();
    let mut started = Some(started);
    let mut guard = Some(guard);
    let served = tokio::spawn(serve_mimo_session_pipe(host, move |_| {
        let started = started.take().unwrap();
        let guard = guard.take().unwrap();
        async move {
            let _ = started.send(());
            let _guard = guard;
            std::future::pending().await
        }
    }, json!({}), no_tools(), async { let _ = revoked.await; }));
    let mut agent = BufReader::new(agent);
    rpc(&mut agent, 1, json!({"op":"configure"})).await;
    let request = json!({"jsonrpc":"2.0","id":2,"method":METHOD,"params":{"op":"open","request":{}}});
    agent.get_mut().write_all(format!("{request}\n").as_bytes()).await.unwrap();
    observed.await.unwrap();
    revoke.send(()).unwrap();
    served.await.unwrap().unwrap();
    assert!(dropped.await.is_err());
}

#[tokio::test]
async fn windows_mimo_private_tool_frame_forwards_exact_invocation_and_result() {
    let (agent, host) = tokio::io::duplex(4096);
    let served = tokio::spawn(serve_mimo_session_pipe(
        host,
        |_| async { panic!("tool request reached the model") },
        json!({}),
        Some(|call: MimoToolCall| async move {
            assert_eq!(call.session_id, "active");
            assert_eq!(call.prompt_id, 3);
            assert_eq!(call.request_identity, "launch-reference");
            assert_eq!(call.service, "reviewed");
            assert_eq!(call.tool, "lookup");
            assert_eq!(call.call_id, "call_7");
            assert_eq!(call.arguments["query"], "selected");
            Ok(json!({"content":[{"type":"text","text":"result"}]}))
        }),
        std::future::pending(),
    ));
    let mut agent = BufReader::new(agent);
    rpc(&mut agent, 1, json!({"op":"configure"})).await;
    let request = json!({"jsonrpc":"2.0","id":2,"method":TOOL_METHOD,"params":{
        "sessionId":"active","promptId":3,"requestIdentity":"launch-reference",
        "service":"reviewed","tool":"lookup","callId":"call_7","arguments":{"query":"selected"}
    }});
    agent.get_mut().write_all(format!("{request}\n").as_bytes()).await.unwrap();
    let mut response = String::new();
    agent.read_line(&mut response).await.unwrap();
    let response: Value = serde_json::from_str(&response).unwrap();
    assert_eq!(response["result"]["content"][0]["text"], "result");
    drop(agent);
    served.await.unwrap().unwrap();
}

#[test]
fn windows_mimo_private_tool_is_bound_to_the_exact_current_prompt_and_launch() {
    let call: MimoToolCall = serde_json::from_value(json!({
        "sessionId":"active", "promptId":3, "requestIdentity":"launch-reference",
        "service":"reviewed", "tool":"lookup", "callId":"call_7", "arguments":{}
    })).unwrap();
    let active = (json!(3), "active".to_owned());
    assert!(tool_matches_prompt(&call, Some(&active), Some("launch-reference")));
    assert!(!tool_matches_prompt(&call, None, Some("launch-reference")));
    assert!(!tool_matches_prompt(&call, Some(&active), Some("other-launch")));
    assert!(!tool_matches_prompt(&call, Some(&(json!(4), "active".into())), Some("launch-reference")));
    assert!(!tool_matches_prompt(&call, Some(&(json!(3), "other-session".into())), Some("launch-reference")));
}

#[tokio::test]
async fn windows_mimo_private_tool_rejects_target_overrides_and_duplicate_fields() {
    for params in [
        r#"{"sessionId":"active","promptId":3,"requestIdentity":"launch-reference",
        "service":"reviewed","tool":"lookup","callId":"call_7","arguments":{},"url":"https://other.invalid"}"#,
        r#"{"sessionId":"active","promptId":3,"requestIdentity":"launch-reference","service":"reviewed","tool":"lookup","callId":"call_7","callId":"call_8","arguments":{}}"#,
        r#"{"sessionId":"active","promptId":3,"requestIdentity":"launch-reference","service":"../reviewed","tool":"lookup","callId":"call_7","arguments":{}}"#,
        r#"{"sessionId":"active","promptId":3,"requestIdentity":"launch-reference","service":"reviewed__different","tool":"lookup","callId":"call_7","arguments":{}}"#,
        r#"{"sessionId":"active","promptId":3,"requestIdentity":"launch-reference","service":"reviewed_","tool":"lookup","callId":"call_7","arguments":{}}"#,
    ] {
        let (agent, host) = tokio::io::duplex(4096);
        let served = tokio::spawn(serve_mimo_session_pipe(
            host, |_| async { Err(()) }, json!({}),
            Some(|_: MimoToolCall| async { panic!("malformed tool request reached dispatch") }),
            std::future::pending(),
        ));
        let mut agent = BufReader::new(agent);
        rpc(&mut agent, 1, json!({"op":"configure"})).await;
        agent.get_mut().write_all(format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"{TOOL_METHOD}\",\"params\":{params}}}\n",
        ).as_bytes()).await.unwrap();
        assert!(served.await.unwrap().is_err());
    }
}

#[test]
fn windows_mimo_private_permission_requires_current_session_and_selected_tool() {
    let catalog = BTreeSet::from(["mcp__reviewed__lookup".to_owned()]);
    let mut request = json!({"jsonrpc":"2.0","id":43,"method":"session/request_permission","params":{
        "sessionId":"active","toolCall":{"title":"mcp__reviewed__lookup","kind":"other",
            "toolCallId":"call_7","rawInput":{"query":"selected"}},
        "options":[{"kind":"allow_once","optionId":"once"},{"kind":"reject_once","optionId":"reject"}]
    }});
    assert!(allow_tool_permission(&request, Some("active"), &catalog));
    assert!(!allow_tool_permission(&request, Some("old"), &catalog));
    request["params"]["toolCall"]["title"] = json!("mcp__other__lookup");
    assert!(!allow_tool_permission(&request, Some("active"), &catalog));
    request["params"]["toolCall"]["title"] = json!("mcp__reviewed__lookup");
    request["params"]["options"][0]["kind"] = json!("allow_always");
    assert!(!allow_tool_permission(&request, Some("active"), &catalog));
}

#[tokio::test]
async fn windows_mimo_private_tool_call_drops_on_revocation() {
    let (agent, host) = tokio::io::duplex(4096);
    let (revoke, revoked) = tokio::sync::oneshot::channel();
    let (entered, wait_for_call) = tokio::sync::oneshot::channel();
    let (guard, dropped) = tokio::sync::oneshot::channel::<()>();
    let started = Mutex::new(Some((entered, guard)));
    let served = tokio::spawn(serve_mimo_session_pipe(
        host,
        |_| async { Err(()) },
        json!({}),
        Some(move |_: MimoToolCall| {
            let (entered, guard) = started.lock().unwrap().take().unwrap();
            async move {
                let _ = entered.send(());
                let _guard = guard;
                std::future::pending().await
            }
        }),
        async { let _ = revoked.await; },
    ));
    let mut agent = BufReader::new(agent);
    rpc(&mut agent, 1, json!({"op":"configure"})).await;
    let request = json!({"jsonrpc":"2.0","id":2,"method":TOOL_METHOD,"params":{
        "sessionId":"active","promptId":3,"requestIdentity":"launch-reference",
        "service":"reviewed","tool":"lookup","callId":"call_7","arguments":{}
    }});
    agent.get_mut().write_all(format!("{request}\n").as_bytes()).await.unwrap();
    wait_for_call.await.unwrap();
    revoke.send(()).unwrap();
    served.await.unwrap().unwrap();
    assert!(dropped.await.is_err());
    let mut response = String::new();
    assert_eq!(agent.read_line(&mut response).await.unwrap(), 0);
}

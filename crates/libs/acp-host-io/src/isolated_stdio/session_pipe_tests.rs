use super::*;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
use tokio::sync::oneshot;

async fn send(pipe: &mut (impl AsyncWrite + Unpin), value: Value) {
    let mut bytes = serde_json::to_vec(&value).unwrap();
    bytes.push(b'\n');
    pipe.write_all(&bytes).await.unwrap();
}

fn model_request(id: u64, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":METHOD,"params":params})
}

#[test]
fn stakpak_acp_session_uses_only_its_scratch_directory() {
    let mut request = json!({"params":{"cwd":"C:/host/project","mcpServers":[]}});
    restrict_session_setup(&mut request, "C:/private/appcontainer/Workspace").unwrap();
    assert_eq!(request["params"]["cwd"], "C:/private/appcontainer/Workspace");
    request["params"]["mcpServers"] = json!([{"type":"http","url":"http://127.0.0.1:7"}]);
    assert!(restrict_session_setup(&mut request, "C:/private/appcontainer/Workspace").is_err());
}

#[tokio::test]
async fn stakpak_session_pipe_dispatches_only_the_model_operations() {
    let (agent, host) = tokio::io::duplex(4096);
    let served = tokio::spawn(serve_stakpak_session_pipe(host, |payload| async move {
        match payload["op"].as_str() {
            Some("open") if payload["request"]["stream"] == true => Ok(json!({"stream": 7})),
            Some("read") if payload["stream"] == 7 => Ok(json!({"data":[79,75]})),
            _ => Err(()),
        }
    }, std::future::pending()));
    let mut agent = BufReader::new(agent);
    for (id, params, expected) in [
        (1, json!({"op":"open","request":{"stream":true}}), json!({"stream":7})),
        (2, json!({"op":"read","stream":7}), json!({"data":[79,75]})),
    ] {
        send(agent.get_mut(), model_request(id, params)).await;
        let mut response = String::new();
        agent.read_line(&mut response).await.unwrap();
        assert_eq!(serde_json::from_str::<Value>(&response).unwrap(),
                   json!({"jsonrpc":"2.0","id":id,"result":expected}));
    }
    drop(agent);
    served.await.unwrap().unwrap();
}

#[tokio::test]
async fn stakpak_session_pipe_rejects_url_workspace_and_unknown_rpc_before_dispatch() {
    for request in [
        model_request(1, json!({"op":"open","request":{},"url":"https://example.invalid"})),
        model_request(1, json!({"op":"open","request":{"baseURL":"https://example.invalid"}})),
        model_request(1, json!({"op":"read","stream":1,"workspace":"C:/other"})),
        model_request(1, json!({"op":"fs/read_text_file","path":"C:/other"})),
        json!({"jsonrpc":"2.0","id":1,"method":"mcp/tools/call","params":{"op":"read","stream":1}}),
    ] {
        let (mut agent, host) = tokio::io::duplex(4096);
        send(&mut agent, request).await;
        let denied = serve_stakpak_session_pipe(host, |_| async { panic!("dispatched invalid input") },
                                               std::future::pending()).await;
        assert!(denied.is_err());
    }
}

#[tokio::test]
async fn stakpak_session_pipe_rejects_an_already_consumed_sequence() {
    let (agent, host) = tokio::io::duplex(4096);
    let mut dispatched = false;
    let served = tokio::spawn(serve_stakpak_session_pipe(host, move |_| {
        assert!(!std::mem::replace(&mut dispatched, true));
        async { Ok(json!({"closed": true})) }
    }, std::future::pending()));
    let mut agent = BufReader::new(agent);
    let request = model_request(1, json!({"op":"close","stream":7}));
    send(agent.get_mut(), request.clone()).await;
    let mut response = String::new();
    agent.read_line(&mut response).await.unwrap();
    assert!(serde_json::from_str::<Value>(&response).unwrap()["result"]["closed"] == true);
    send(agent.get_mut(), request).await;
    assert!(served.await.unwrap().is_err());
}

#[tokio::test]
async fn stakpak_session_pipe_revocation_drops_pending_model_request() {
    let (mut agent, host) = tokio::io::duplex(4096);
    let (revoke, revoked) = oneshot::channel();
    let (started_tx, started_rx) = oneshot::channel();
    let (dropped_tx, dropped_rx) = oneshot::channel::<()>();
    let mut started_tx = Some(started_tx);
    let mut dropped_tx = Some(dropped_tx);
    let served = tokio::spawn(serve_stakpak_session_pipe(host, move |_| {
        let started = started_tx.take().unwrap();
        let drop_guard = dropped_tx.take().unwrap();
        async move {
            let _ = started.send(());
            let _guard = drop_guard;
            std::future::pending().await
        }
    }, async { let _ = revoked.await; }));
    send(&mut agent, model_request(1, json!({"op":"open","request":{}}))).await;
    started_rx.await.unwrap();
    revoke.send(()).unwrap();
    served.await.unwrap().unwrap();
    assert!(dropped_rx.await.is_err());
}

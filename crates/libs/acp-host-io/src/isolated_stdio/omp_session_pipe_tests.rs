use super::*;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

#[test]
fn windows_omp_pipe_replays_only_the_bound_model_before_prompt() {
    let selected = "shiju-session/exact-model";
    let request = json!({"method":"session/set_model", "params":{"modelId":selected}});
    restrict_model_selection(&request, selected, false).unwrap();
    assert!(restrict_model_selection(&request, selected, true).is_err());
    assert!(restrict_model_selection(&request, "shiju-session/other", false).is_err());
    assert!(restrict_model_selection(&json!({"params":{}}), selected, false).is_err());
}

async fn rpc(pipe: &mut BufReader<tokio::io::DuplexStream>, id: u64, params: Value) -> Value {
    let request = json!({"jsonrpc":"2.0", "id":id, "method":METHOD, "params":params});
    pipe.get_mut().write_all(format!("{request}\n").as_bytes()).await.unwrap();
    let mut response = String::new();
    pipe.read_line(&mut response).await.unwrap();
    serde_json::from_str(&response).unwrap()
}

#[tokio::test]
async fn windows_omp_pipe_bootstraps_once_then_forwards_bound_stream_bytes() {
    let (agent, host) = tokio::io::duplex(4096);
    let configuration = json!({"model":"shiju-session/exact", "permission":{"*":"deny"}});
    let expected = configuration.clone();
    let served = tokio::spawn(serve_omp_session_pipe(host, |value| async move {
        match value["op"].as_str() {
            Some("open") => Ok(json!({"stream":3})),
            Some("read") => Ok(json!({"data":[228,184,173]})),
            Some("close") => Ok(json!({"closed":true})),
            _ => panic!("unexpected model operation"),
        }
    }, configuration, std::future::pending()));
    let mut agent = BufReader::new(agent);
    assert_eq!(rpc(&mut agent, 1, json!({"op":"configure"})).await["result"], expected);
    assert_eq!(rpc(&mut agent, 2, json!({"op":"open","request":{"stream":true}})).await["result"]["stream"], 3);
    assert_eq!(rpc(&mut agent, 3, json!({"op":"read","stream":3})).await["result"]["data"], json!([228,184,173]));
    assert_eq!(rpc(&mut agent, 4, json!({"op":"close","stream":3})).await["result"]["closed"], true);
    drop(agent);
    served.await.unwrap().unwrap();
}

#[tokio::test]
async fn windows_omp_pipe_rejects_reconfiguration_target_override_and_unknown_methods() {
    for request in [
        json!({"jsonrpc":"2.0","id":2,"method":METHOD,"params":{"op":"configure"}}),
        json!({"jsonrpc":"2.0","id":1,"method":METHOD,"params":{"op":"close","stream":1}}),
        json!({"jsonrpc":"2.0","id":2,"method":METHOD,"params":{"op":"open","request":{"url":"https://other.invalid"}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"mcp/tools/call","params":{"op":"read","stream":1}}),
        json!({"jsonrpc":"2.0","id":2,"method":METHOD,"params":{"op":"fs/read","path":"C:/host"}}),
    ] {
        let (agent, host) = tokio::io::duplex(4096);
        let served = tokio::spawn(serve_omp_session_pipe(host, |_| async {
            panic!("invalid input reached model dispatch")
        }, json!({}), std::future::pending()));
        let mut agent = BufReader::new(agent);
        rpc(&mut agent, 1, json!({"op":"configure"})).await;
        agent.get_mut().write_all(format!("{request}\n").as_bytes()).await.unwrap();
        assert!(served.await.unwrap().is_err());
    }
}

#[tokio::test]
async fn windows_omp_pipe_revokes_pending_model_without_detached_work() {
    let (agent, host) = tokio::io::duplex(4096);
    let (revoke, revoked) = tokio::sync::oneshot::channel();
    let (started, observed) = tokio::sync::oneshot::channel();
    let (guard, dropped) = tokio::sync::oneshot::channel::<()>();
    let mut started = Some(started);
    let mut guard = Some(guard);
    let served = tokio::spawn(serve_omp_session_pipe(host, move |_| {
        let started = started.take().unwrap();
        let guard = guard.take().unwrap();
        async move {
            let _ = started.send(());
            let _guard = guard;
            std::future::pending().await
        }
    }, json!({}), async { let _ = revoked.await; }));
    let mut agent = BufReader::new(agent);
    rpc(&mut agent, 1, json!({"op":"configure"})).await;
    let request = json!({"jsonrpc":"2.0","id":2,"method":METHOD,"params":{"op":"open","request":{}}});
    agent.get_mut().write_all(format!("{request}\n").as_bytes()).await.unwrap();
    observed.await.unwrap();
    revoke.send(()).unwrap();
    served.await.unwrap().unwrap();
    assert!(dropped.await.is_err());
}

use super::collaboration::*;
use super::gateway::{GatewaySessionSeed, GatewayUiRuntime};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread,
    time::Duration,
};
use vw_api_session::{CollaborationIntent, CollaborationMode};
use vw_gateway_client::{GatewayChatStreamRequest, GatewayEndpoint};

fn runtime(port: u16) -> GatewayUiRuntime {
    GatewayUiRuntime::from_endpoint(
        GatewayEndpoint::new("127.0.0.1", port),
        GatewaySessionSeed::new("/repo".into()).with_id(Some("s".into())),
    )
    .unwrap()
}

fn request(rt: &GatewayUiRuntime) -> GatewayChatStreamRequest {
    rt.collaboration_request(
        &GatewayChatStreamRequest {
            messages: vec![json!({"role":"user","content":"审查"})],
            ..Default::default()
        },
        &CollaborationIntent {
            body: "审查".into(),
            mode: CollaborationMode::Plan,
            selection: None,
        },
    )
    .unwrap()
}

fn server(replies: Vec<String>) -> (GatewayUiRuntime, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let rt = runtime(listener.local_addr().unwrap().port());
    (
        rt,
        thread::spawn(move || {
            let mut requests = Vec::new();
            for body in replies {
                let (mut socket, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(&socket);
                let mut headers = String::new();
                while reader.read_line(&mut headers).unwrap() > 0 && !headers.ends_with("\r\n\r\n")
                {
                }
                let size = headers
                    .lines()
                    .find_map(|line| {
                        line.to_lowercase().strip_prefix("content-length: ")?.parse::<usize>().ok()
                    })
                    .unwrap_or(0);
                let mut bytes = vec![0; size];
                reader.read_exact(&mut bytes).unwrap();
                requests.push(headers + std::str::from_utf8(&bytes).unwrap());
                let kind =
                    if body.starts_with('{') { "application/json" } else { "text/event-stream" };
                write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                for part in body.as_bytes().chunks(5) {
                    if socket.write_all(part).is_err() {
                        break;
                    }
                }
            }
            requests
        }),
    )
}

fn snapshot(seq: u64, status: &str) -> Value {
    json!({"parent_session_id":"s","parent_message_id":"m","run_id":"r","request_id":"req",
    "seq":seq,"plan_version":1,"created_at_ms":1,"updated_at_ms":2,"status":status,
    "summary":"结论\n通过","actions":[],"attempts":[]})
}

fn frame(id: u64, seq: u64, status: &str) -> String {
    let mut data = snapshot(seq, status);
    data.as_object_mut().unwrap().remove("attempts");
    data["changed_attempts"] = json!([]);
    data["type"] = json!("chat.collaboration");
    format!("id: {id}\ndata: {data}\n\n")
}

#[test]
fn collab_24_reconnect_utf8_and_unique_terminal() {
    let (rt, requests) = server(vec![
        frame(1, 1, "accepted"),
        format!(
            "{}{}{}id: 4\ndata: {{\"type\":\"chat.done\"}}\n\n",
            frame(1, 1, "accepted"),
            frame(2, 2, "succeeded"),
            frame(3, 2, "succeeded")
        ),
    ]);
    let mut lines = vec![];
    let result = rt
        .stream_collaboration_blocking(&request(&rt), "req", Default::default(), |event| {
            if let Some(line) = event.json_line() {
                lines.push(line);
            }
            true
        })
        .unwrap();
    assert_eq!(result.exit, CollaborationExit::Succeeded);
    lines.push(result.json_line());
    assert_eq!(lines.len(), 2);
    for line in lines {
        assert_eq!(line.lines().count(), 1);
        let parsed: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(parsed["request_id"], "req");
        eprintln!("{line}");
    }
    assert_eq!(result.answer.as_deref(), Some("结论\n通过"));
    let sent = requests.join().unwrap();
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|r| {
        r.starts_with("POST /v1/chat/collaboration/stream?directory=%2Frepo ")
            && r.contains("审查")
            && r.to_lowercase().contains("x-vw-stream-request-id: req")
    }));
    assert!(sent[1].to_lowercase().contains("last-event-id: 1"));
}

#[tokio::test]
async fn collab_24_gap_and_disconnect_recover_by_detail() {
    for mut replies in
        [vec![frame(1, 3, "succeeded")], vec![frame(1, 1, "accepted"), String::new()]]
    {
        replies.push(snapshot(3, "succeeded").to_string());
        let (rt, requests) = server(replies);
        let result =
            rt.stream_collaboration(&request(&rt), "req", Default::default(), |_| true).await;
        assert_eq!(result.exit, CollaborationExit::Succeeded);
        assert!(
            requests
                .join()
                .unwrap()
                .last()
                .unwrap()
                .starts_with("GET /v1/session/s/collaborations/r?directory=%2Frepo ")
        );
    }
}

#[tokio::test]
async fn collab_24_empty_unknown_unavailable_and_approval_requires_external_action() {
    let (rt, requests) = server(vec![String::new(), String::new()]);
    let run = || async {
        rt.stream_collaboration(&request(&rt), "req", Default::default(), |_| true).await.exit
    };
    assert_eq!(run().await, CollaborationExit::Unknown);
    assert_eq!(requests.join().unwrap().len(), 2);
    assert_eq!(run().await, CollaborationExit::Unavailable);
    let mut denied = snapshot(2, "failed");
    denied["error"] = json!("approval_timeout");
    let (rt, requests) = server(vec![
        frame(1, 1, "running")
            + "id: 2\ndata: {\"type\":\"chat.question_raised\",\"session_id\":\"s\"}\n\nid: 3\ndata: {\"type\":\"chat.done\"}\n\n",
        denied.to_string(),
    ]);
    let result = rt.stream_collaboration(&request(&rt), "req", Default::default(), |_| true).await;
    assert_eq!(result.exit, CollaborationExit::Failed);
    assert_eq!(
        result.snapshot.unwrap().run.error,
        Some(vw_api_session::CollaborationError::ApprovalTimeout)
    );
    assert!(requests.join().unwrap()[1].starts_with("GET "));
}

#[tokio::test]
async fn collab_24_detach_timeout_and_explicit_versioned_stop() {
    let (rt, requests) = server(vec![
        frame(1, 1, "accepted"),
        snapshot(1, "running").to_string(),
        snapshot(2, "cancelled").to_string(),
    ]);
    let result =
        rt.stream_collaboration(&request(&rt), "req", CollaborationWait::Start, |_| true).await;
    assert_eq!(result.exit, CollaborationExit::Accepted);
    let timed = rt.wait_collaboration("s", "r", Duration::from_millis(200), |_| true).await;
    assert_eq!(timed.exit, CollaborationExit::TimedOut);
    assert_eq!(timed.snapshot.unwrap().run.seq, 1);
    let stopped = rt.stop_collaboration("s", "r", 1).await.unwrap();
    assert_eq!(stopped.run.status, vw_api_session::CollaborationStatus::Cancelled);
    let sent = requests.join().unwrap();
    assert!(sent[1].starts_with("GET "));
    assert!(sent[2].starts_with("POST /v1/session/s/collaborations/r/stop?directory=%2Frepo "));
    assert!(sent[2].contains("\"expected_seq\":1"));
}

#[tokio::test]
async fn collab_24_lost_snapshot_preserves_recovery_ids() {
    let (rt, requests) = server(vec![frame(1, 1, "running"), String::new(), "{}".into()]);
    let result = rt.stream_collaboration(&request(&rt), "req", Default::default(), |_| true).await;
    assert_eq!(result.exit, CollaborationExit::Unknown);
    assert_eq!(result.run_id.as_deref(), Some("r"));
    assert_eq!(result.request_id.as_deref(), Some("req"));
    assert_eq!(requests.join().unwrap().len(), 3);
}

#[tokio::test]
async fn collab_24_only_wire_answer_and_committed_success() {
    let (rt, requests) = server(vec![format!(
        "{}id: 2\ndata: {{\"type\":\"chat.delta\",\"delta\":\"最终答复\"}}\n\n{}id: 4\ndata: {{\"type\":\"chat.done\"}}\n\n",
        frame(1, 1, "running"),
        frame(3, 2, "succeeded")
    )]);
    let result = rt.stream_collaboration(&request(&rt), "req", Default::default(), |_| true).await;
    assert_eq!(result.answer.as_deref(), Some("最终答复"));
    assert_eq!(requests.join().unwrap().len(), 1);
}

#[tokio::test]
async fn collab_24_foreign_run_and_ordinary_request_are_not_dispatched_as_collaboration() {
    let (rt, requests) = server(vec![frame(1, 1, "accepted").replace("\"req\"", "\"other\"")]);
    let mut ordinary = request(&rt);
    ordinary.options = None;
    let result = rt.stream_collaboration(&ordinary, "req", Default::default(), |_| true).await;
    assert_eq!(result.exit, CollaborationExit::Rejected);
    let foreign =
        rt.stream_collaboration(&request(&rt), "req", CollaborationWait::Start, |_| true).await;
    assert_eq!(foreign.exit, CollaborationExit::Unknown);
    assert!(foreign.run_id.is_none());
    assert_eq!(requests.join().unwrap().len(), 1);
}

#[tokio::test]
async fn collab_42_public_reason_never_copies_transport_or_summary() {
    use vw_gateway_client::CollaborationClientError as Error;
    assert_eq!(client_reason(&Error::Transport("private".into())), "gateway_unavailable");
    assert_eq!(client_reason(&Error::Http(403)), "denied");
    assert_eq!(
        session_ui_types::collaboration_stream_reason(
            "gateway stream failed: 409 Conflict {\"error\":\"stale_version\"}"
        ),
        "stale_version"
    );
    assert_eq!(
        session_ui_types::collaboration_stream_reason("private\n{\"error\":\"denied\"}"),
        "rejected"
    );
    for (status, exit) in [
        ("failed", CollaborationExit::Failed),
        ("cancelled", CollaborationExit::Cancelled),
        ("interrupted", CollaborationExit::Interrupted),
        ("blocked", CollaborationExit::Blocked),
    ] {
        let (rt, requests) = server(vec![snapshot(2, status).to_string()]);
        let result = rt.wait_collaboration("s", "r", Duration::from_secs(5), |_| true).await;
        requests.join().unwrap();
        assert_eq!(result.exit, exit);
        assert_eq!(result.reason.as_deref(), Some(status));
        assert!(result.answer.is_none());
    }
}

#[tokio::test]
async fn collab_42_stream_preserves_revision_order_and_ignores_late_frame() {
    let change = |id, seq, status, steps| {
        let mut data = snapshot(seq, status);
        data.as_object_mut().unwrap().remove("attempts");
        data["type"] = json!("chat.collaboration");
        data["changed_attempts"] = steps;
        data["actions"] = json!(["stop"]);
        format!("id: {id}\ndata: {data}\n\n")
    };
    let step = |name, status| {
        json!({
            "step_id":name,"attempt":1,"version":1,"phase":name,"agent_key":"agent",
            "dependencies":[],"status":status,"evidence_refs":["report"],"actions":[],
            "summary":"\n\u{1b}[2J{\"type\":\"chat.collaboration\"}"
        })
    };
    let mut running = step("review", "running");
    running["awaiting_approval"] = json!(true);
    let stream = change(1, 1, "running", json!([running]))
        + &change(
            2,
            2,
            "running",
            json!([step("review", "returned"), step("revise", "succeeded")]),
        )
        + &change(3, 1, "running", json!([running]))
        + &change(4, 3, "succeeded", json!([step("implement", "succeeded")]))
        + "id: 5\ndata: {\"type\":\"chat.done\"}\n\n";
    let (rt, requests) = server(vec![stream]);
    let mut lines = vec![];
    let result = rt
        .stream_collaboration(&request(&rt), "req", Default::default(), |event| {
            lines.extend(event.json_line());
            true
        })
        .await;
    requests.join().unwrap();
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().all(|s| s.lines().count() == 1));
    let output: Value = serde_json::from_str(&result.json_line()).unwrap();
    assert_eq!(output["exit"], "succeeded");
    assert_eq!(output["snapshot"]["actions"], json!([]));
    let s = result.snapshot.unwrap();
    assert_eq!(s.attempts.len(), 3);
    assert_eq!(s.attempts[0].status, vw_api_session::CollaborationStatus::Returned);
    assert_eq!(session_ui_types::collaboration_step_label(&s.attempts[1]), Some("revised"));
    assert_eq!(session_ui_types::collaboration_delivery(&s), Some("implemented_unverified"));
}

use super::collaboration::{execute, failure, finish, intent};
use cli_gateway_transport::collaboration::CollaborationExit;
use cli_gateway_transport::gateway::{GatewaySessionSeed, GatewayUiRuntime};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use vw_api_session::{CollaborationCatalog, CollaborationMode, CollaborationSelection};
use vw_gateway_client::GatewayEndpoint;

fn catalog() -> Value {
    json!({"agents":[{"key":"a","display_name":"Alias","runtime":"native","model_source":"inherited"}],"modes":["direct","plan"],"actions":[]})
}

#[test]
fn collab_31_plan_and_direct_use_only_available_keys() {
    let mut catalog: CollaborationCatalog = serde_json::from_value(catalog()).unwrap();
    let keys = vec!["a".to_string(), "a".to_string()];
    let plan = intent(&catalog, " review ", &keys).unwrap();
    assert_eq!(plan.mode, CollaborationMode::Plan);
    assert_eq!(plan.body, " review ");
    assert_eq!(plan.selection, Some(CollaborationSelection::Keys(keys.clone())));
    assert!(intent(&catalog, "review", &[]).unwrap().selection.is_none());
    catalog.modes = vec![CollaborationMode::Direct];
    assert!(intent(&catalog, "review", &[]).is_err());
    assert_eq!(intent(&catalog, "review", &keys).unwrap().selection, plan.selection);
    assert!(intent(&catalog, "review", &["Alias".into()]).is_err());
    catalog.agents[0].unavailable_reason = Some(vw_api_session::CollaborationError::Denied);
    assert!(intent(&catalog, "review", &keys).is_err());
}

fn frame(seq: u64, status: &str) -> String {
    let data = json!({"type":"chat.collaboration","parent_session_id":"s","parent_message_id":"m","run_id":"r","request_id":"req",
    "seq":seq,"plan_version":1,"created_at_ms":1,"updated_at_ms":2,"status":status,
    "summary":"review complete","actions":[],"changed_attempts":[]});
    format!("id: {seq}\ndata: {data}\n\n")
}

async fn capture(
    replies: Vec<(&'static str, String)>,
    jsonl: bool,
) -> (bool, String, String, Vec<String>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let rt = GatewayUiRuntime::from_endpoint(
        GatewayEndpoint::new("127.0.0.1", address.port()),
        GatewaySessionSeed::new("/repo".into()),
    )
    .unwrap();
    let server = std::thread::spawn(move || {
        let mut requests = Vec::new();
        for (status, body) in replies {
            let (mut socket, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&socket);
            let mut headers = String::new();
            while reader.read_line(&mut headers).unwrap() > 0 && !headers.ends_with("\r\n\r\n") {}
            if headers.is_empty() {
                break;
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
            let kind = if body.starts_with('{') { "application/json" } else { "text/event-stream" };
            write!(socket,"HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        }
        requests
    });
    let (mut out, mut err) = (vec![], vec![]);
    super::run_tests::reset_recording();
    let result = execute(&rt, "req", "review", &["a".into()], jsonl, &mut out, &mut err).await;
    super::run_tests::assert_no_local_agent_calls();
    // Wake the fixture if a regression causes fewer requests than expected.
    drop(std::net::TcpStream::connect(address));
    (
        result.is_ok(),
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
        server.join().unwrap(),
    )
}

#[tokio::test]
async fn collab_31_reconnect_outputs_one_answer_or_result() {
    for jsonl in [false, true] {
        let (ok, out, err, sent) = capture(
            vec![
                ("200 OK", catalog().to_string()),
                ("200 OK", frame(1, "accepted")),
                (
                    "200 OK",
                    format!("{}id: 3\ndata: {{\"type\":\"chat.done\"}}\n\n", frame(2, "succeeded")),
                ),
            ],
            jsonl,
        )
        .await;
        assert!(ok, "{out} {err}");
        assert!(sent[1].contains("/v1/chat/collaboration/stream?directory=%2Frepo"));
        assert!(sent[2].to_lowercase().contains("last-event-id: 1"));
        if jsonl {
            let lines: Vec<Value> =
                out.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
            assert_eq!(lines.len(), 2);
            assert_eq!(lines[0]["type"], "progress");
            assert_eq!(lines[1]["type"], "result");
            assert_eq!(lines[1]["answer"], "review complete");
        } else {
            assert_eq!(out, "review complete\n");
            assert!(err.contains("run_id=r"));
        }
    }
}

#[tokio::test]
async fn collab_31_gateway_rejection_and_tool_denial_are_terminal() {
    for replies in [
        vec![("403 Forbidden", r#"{"error":"denied"}"#.into())],
        vec![
            ("200 OK", catalog().to_string()),
            ("403 Forbidden", r#"{"error":"insufficient_capability"}"#.into()),
        ],
    ] {
        let (ok, out, _, _) = capture(replies, true).await;
        assert!(!ok);
        let result: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(result["type"], "result");
        assert_eq!(result["exit"], "rejected");
        assert!(result["answer"].is_null());
    }
}

#[test]
fn collab_31_broken_pipe_propagates_and_plain_failure_has_no_answer() {
    struct Closed;
    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let result = || failure("req", CollaborationExit::Rejected, "Denied");
    let mut out = Vec::new();
    assert!(finish(result(), false, &mut out, &mut Vec::new()).is_err());
    assert!(out.is_empty());
    let error = finish(result(), true, &mut Closed, &mut Vec::new()).unwrap_err();
    assert_eq!(
        error.downcast_ref::<std::io::Error>().unwrap().kind(),
        std::io::ErrorKind::BrokenPipe
    );
}

#[tokio::test]
async fn collab_31_approval_waits_for_external_action_without_granting() {
    let denied = json!({"parent_session_id":"s","parent_message_id":"m","run_id":"r","request_id":"req",
        "seq":2,"plan_version":1,"created_at_ms":1,"updated_at_ms":2,"status":"failed",
        "error":"approval_timeout","summary":"","actions":[],"attempts":[]});
    let (ok,out,err,sent)=capture(vec![
        ("200 OK",catalog().to_string()),
        ("200 OK",frame(1,"running")+"id: 2\ndata: {\"type\":\"chat.question_raised\",\"session_id\":\"s\"}\n\nid: 3\ndata: {\"type\":\"chat.done\"}\n\n"),
        ("200 OK",denied.to_string()),
    ],false).await;
    assert!(!ok);
    assert!(out.is_empty());
    assert!(err.contains("approvals"));
    assert!(sent[2].starts_with("GET /v1/session/s/collaborations/r"));
}

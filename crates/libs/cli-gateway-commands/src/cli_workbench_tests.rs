use std::ffi::OsString;
use std::io::{Cursor, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use clap::Parser;
use serde_json::{Value, json};

use super::{MAX_TEXT_BYTES, run_with_io};
use crate::session_tests::{RecordedRequest, read_request};
use crate::test_cli::{Cli, Commands};

const SESSIONS: &str = "/v1/projects/demo/cli-workbench/sessions";
const PROJECT_LOOKUP: &str = "/v1/cli-workbench/projects?catalog_only=true&directory=";
const SESSION_ID: &str = "session-a";
const REQUEST_ID: &str = "review-01";

#[tokio::test(flavor = "current_thread")]
async fn cli_workbench_command_list_preserves_native_activity() {
    let native = |id: &str, state: &str, activity: Option<&str>| {
        let mut session = json!({
            "id": id,
            "project_id": "demo",
            "directory": "/demo",
            "target": {"kind": "native_cli", "app_id": "codex"},
            "state": state,
            "capabilities": {"available": true, "terminal": true, "delivery": "draft"}
        });
        if let Some(activity) = activity {
            session["agent_activity"] = json!(activity);
        }
        session
    };
    let acp = |id: &str, state: &str| {
        json!({
            "id": id,
            "project_id": "demo",
            "directory": "/demo",
            "target": {"kind": "acp", "agent": "acp-claude"},
            "state": state,
            "capabilities": {"available": true, "terminal": false, "delivery": "structured"}
        })
    };
    let sessions = json!([
        native("native-a", "running", Some("working")),
        native("native-b", "running", Some("needs_input")),
        native("native-c", "running", Some("idle")),
        native("native-d", "running", None),
        native("native-e", "exited", None),
        acp("acp-a", "running"),
        acp("acp-b", "ready"),
    ]);
    let (port, requests) = serve([Reply::json("200 OK", sessions.clone())]);
    let child = json!({"port": port, "project_id": "demo", "token": "fixture-token"});

    let (result, output) = run(0, &["list"], b"", Some(child.to_string().into())).await;
    result.unwrap();
    assert_eq!(next_request(&requests).path, SESSIONS);
    assert_eq!(output, json!({"ok": true, "result": sessions}));
}

#[tokio::test(flavor = "current_thread")]
async fn cli_workbench_command_lists_starts_and_reads_the_same_delivery() {
    let accepted = message("accepted", 1, "");
    let completed = message("completed", 3, "review complete");
    let session = json!({
        "id": SESSION_ID,
        "project_id": "demo",
        "directory": "/demo",
        "target": {"kind": "acp", "agent": "acp-claude"},
        "state": "ready",
        "capabilities": {"available": true, "terminal": false, "delivery": "structured"}
    });
    let (port, requests) = serve([
        Reply::json("200 OK", json!([session])),
        Reply::json("201 Created", session.clone()),
        Reply::json("200 OK", accepted.clone()),
        Reply::json("200 OK", accepted.clone()),
        Reply::json("200 OK", completed.clone()),
        Reply::json("200 OK", completed.clone()),
    ]);

    let (result, list) = run(port, &["list"], b"", None).await;
    result.unwrap();
    assert_eq!(list["result"], json!([session]));
    let request = next_request(&requests);
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, SESSIONS);
    assert!(request.headers.iter().any(|h| h.eq_ignore_ascii_case("x-user-id: fixture-user")));

    let (result, started) = run(
        port,
        &[
            "start",
            "acp",
            "acp-claude",
            "--model-source",
            "cli-local",
            "--yes",
            "--directory",
            "/demo",
        ],
        b"",
        None,
    )
    .await;
    result.unwrap();
    assert_eq!(started["result"], session);
    let request = next_request(&requests);
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, SESSIONS);
    assert_eq!(
        request.body,
        json!({
            "target": session["target"], "directory": "/demo", "acp": {"model_source": "cli_local"}
        })
    );

    let (result, sent) = run(
        port,
        &["send", SESSION_ID, "--request-id", REQUEST_ID, "--yes"],
        "请检查改动\n".as_bytes(),
        None,
    )
    .await;
    result.unwrap();
    assert_eq!(sent["result"], accepted);
    let request = next_request(&requests);
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, format!("{SESSIONS}/{SESSION_ID}/messages"));
    assert_eq!(request.body, json!({"request_id": REQUEST_ID, "text": "请检查改动\n"}));

    for command in ["wait", "read"] {
        let (result, output) =
            run(port, &[command, SESSION_ID, "--request-id", REQUEST_ID], b"", None).await;
        result.unwrap();
        assert_eq!(output, json!({"ok": true, "result": completed}));
    }
    let path = delivery_path();
    for expected in [path.clone(), format!("{path}/events?after_revision=1"), path] {
        let request = next_request(&requests);
        assert_eq!(request.method, "GET");
        assert_eq!(request.path, expected);
    }
}

#[tokio::test(flavor = "current_thread")]
async fn cli_workbench_codex_defaults_to_native_and_supports_managed_models() {
    let native = json!({"kind": "native_cli", "app_id": "codex"});
    let acp = json!({"kind": "acp", "agent": "acp-codex"});
    let acp_session = json!({
        "id": SESSION_ID, "project_id": "demo", "directory": "/demo",
        "target": acp, "state": "ready",
        "capabilities": {"available": true, "terminal": false, "delivery": "structured"}
    });
    let (port, requests) = serve([
        Reply::json(
            "201 Created",
            json!({
                "id": SESSION_ID, "project_id": "demo", "directory": "/demo",
                "target": native, "state": "running",
                "capabilities": {"available": true, "terminal": true, "delivery": "draft"}
            }),
        ),
        Reply::json("201 Created", acp_session.clone()),
        Reply::json("201 Created", acp_session),
    ]);

    let (result, output) =
        run(port, &["start", "codex", "--model", "custom/team/model", "--yes"], b"", None).await;
    assert!(result.is_err());
    assert_eq!(output["error"]["code"], "invalid_request");

    let (result, output) = run(
        port,
        &[
            "start",
            "acp",
            "acp-claude",
            "--model-source",
            "cli-local",
            "--model",
            "custom/team/model",
            "--yes",
        ],
        b"",
        None,
    )
    .await;
    assert!(result.is_err());
    assert_eq!(output["error"]["code"], "invalid_request");

    let (result, _) = run(port, &["start", "codex", "--yes"], b"", None).await;
    result.unwrap();
    assert_eq!(next_request(&requests).body, json!({"target": native, "directory": null}));

    let (result, _) = run(port, &["start", "codex", "--engine", "acp", "--yes"], b"", None).await;
    result.unwrap();
    assert_eq!(
        next_request(&requests).body,
        json!({
            "target": acp, "directory": null, "acp": {"model_source": "session_model"}
        })
    );

    let (result, _) = run(
        port,
        &["start", "codex", "--engine", "acp", "--model", "custom/team/model", "--yes"],
        b"",
        None,
    )
    .await;
    result.unwrap();
    assert_eq!(
        next_request(&requests).body,
        json!({"target": acp, "directory": null,
            "acp": {"model_source": "session_model", "model": "custom/team/model"}})
    );
}

#[tokio::test(flavor = "current_thread")]
async fn cli_workbench_prompt_stdin_starts_a_native_turn() {
    let target = json!({"kind": "native_cli", "app_id": "codex"});
    let claude = json!({"kind": "native_cli", "app_id": "claude"});
    let session = |target| {
        Reply::json(
            "201 Created",
            json!({
                "id": SESSION_ID, "project_id": "demo", "directory": "/demo",
                "target": target, "state": "running",
                "capabilities": {"available": true, "terminal": true, "delivery": "draft"}
            }),
        )
    };
    let (port, requests) = serve([session(target.clone()), session(claude.clone())]);

    let prompt = "--示例\n帮我写5篇50字的文章。\n";
    let args = ["start", "codex", "--prompt-stdin", "--yes"];
    let oversized = vec![b'a'; MAX_TEXT_BYTES as usize + 1];
    for (args, input) in [
        (&args[..3], prompt.as_bytes()),
        (&["start", "codex", "--engine", "acp", "--prompt-stdin", "--yes"], prompt.as_bytes()),
        (&args, &b" \n"[..]),
        (&args, &b"x\0y"[..]),
        (&args, &b"\xff"[..]),
        (&args, &oversized[..]),
    ] {
        let (result, output) = run(port, args, input, None).await;
        assert!(result.is_err());
        assert_eq!(output["error"]["code"], "invalid_request");
    }
    assert!(matches!(requests.try_recv(), Err(mpsc::TryRecvError::Empty)));

    let (result, output) = run(port, &args, prompt.as_bytes(), None).await;
    result.unwrap();
    assert_eq!(output["result"]["id"], SESSION_ID);
    let request = next_request(&requests);
    assert_eq!(request.path, SESSIONS);
    assert_eq!(
        request.body,
        json!({"target": target, "directory": null, "initial_prompt": prompt})
    );

    let args = ["start", "native-cli", "claude", "--prompt-stdin", "--yes"];
    let (result, output) = run(port, &args, prompt.as_bytes(), None).await;
    result.unwrap();
    assert_eq!(output["result"]["id"], SESSION_ID);
    let request = next_request(&requests);
    assert_eq!(request.path, SESSIONS);
    assert_eq!(
        request.body,
        json!({"target": claude, "directory": null, "initial_prompt": prompt})
    );
}

#[tokio::test(flavor = "current_thread")]
async fn cli_workbench_command_reports_busy_and_requires_confirmation() {
    let (port, requests) = serve([Reply::json(
        "409 Conflict",
        json!({"code": "busy", "message": "workbench target is busy"}),
    )]);
    let args = ["send", SESSION_ID, "--request-id", REQUEST_ID];
    let (result, output) = run(port, &args, b"review", None).await;
    assert!(result.is_err());
    assert_eq!(output["error"]["code"], "invalid_request");
    assert!(output["error"]["message"].as_str().unwrap().contains("--yes"));
    assert!(matches!(requests.try_recv(), Err(mpsc::TryRecvError::Empty)));

    let args = [args.as_slice(), &["--yes"]].concat();
    let (result, output) = run(port, &args, b"review", None).await;
    assert!(result.is_err());
    assert_eq!(
        output,
        json!({
            "ok": false, "error": {"code": "busy", "message": "workbench target is busy"}
        })
    );
    let request = next_request(&requests);
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, format!("{SESSIONS}/{SESSION_ID}/messages"));
}

#[tokio::test(flavor = "current_thread")]
async fn cli_workbench_command_wait_timeout_preserves_id_for_status() {
    let accepted = message("accepted", 1, "");
    let submitted = message("submitted", 2, "partial");
    let (port, requests) = serve([
        Reply::json("200 OK", accepted.clone()),
        Reply::DisconnectAfter(Duration::from_millis(1250)),
        Reply::json("200 OK", submitted.clone()),
    ]);
    let (result, output) = run(
        port,
        &["wait", SESSION_ID, "--request-id", REQUEST_ID, "--timeout-secs", "1"],
        b"",
        None,
    )
    .await;
    assert!(result.is_err());
    assert_eq!(output["error"]["code"], "timed_out");
    assert_eq!(output["message"], accepted);
    let (result, output) =
        run(port, &["status", SESSION_ID, "--request-id", REQUEST_ID], b"", None).await;
    result.unwrap();
    assert_eq!(output["result"], submitted);
    let path = delivery_path();
    for expected in [path.clone(), format!("{path}/events?after_revision=1"), path] {
        let request = next_request(&requests);
        assert_eq!(request.method, "GET");
        assert_eq!(request.path, expected);
    }
}

#[tokio::test(flavor = "current_thread")]
async fn cli_workbench_command_wait_reports_user_actions() {
    let draft = message("pending_submission", 2, "");
    let mut approval = message("waiting_for_approval", 3, "");
    approval["approval_request_id"] = json!("approval-1");
    let (port, requests) =
        serve([Reply::json("200 OK", draft.clone()), Reply::json("200 OK", approval.clone())]);
    for expected in [draft, approval] {
        let (result, output) =
            run(port, &["wait", SESSION_ID, "--request-id", REQUEST_ID], b"", None).await;
        result.unwrap();
        assert_eq!(output["result"], expected);
        let request = next_request(&requests);
        assert_eq!(request.method, "GET");
        assert_eq!(request.path, delivery_path());
    }
}

#[tokio::test(flavor = "current_thread")]
async fn cli_workbench_command_child_connection_is_project_bound_and_fails_closed() {
    let (port, requests) = serve([Reply::json("200 OK", json!([]))]);
    let context = json!({"port": port, "project_id": "demo", "token": "fixture-token"});
    let child = Some(OsString::from(context.to_string()));

    let (result, output) =
        run(0, &["list", "--project", "another-project"], b"", child.clone()).await;
    assert!(result.is_err());
    assert_eq!(output["error"]["code"], "unauthorized");

    let (result, output) =
        run(0, &["list", "--project", "demo", "--user", "fixture-user"], b"", Some("{}".into()))
            .await;
    assert!(result.is_err());
    assert_eq!(output["error"]["message"], "invalid workbench child context");
    assert!(matches!(requests.try_recv(), Err(mpsc::TryRecvError::Empty)));

    let (result, output) = run(0, &["list"], b"", child).await;
    result.unwrap();
    assert_eq!(output["result"], json!([]));
    let request = next_request(&requests);
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, SESSIONS);
    assert!(
        request
            .headers
            .iter()
            .any(|h| h.eq_ignore_ascii_case("authorization: Bearer fixture-token"))
    );
}

#[tokio::test(flavor = "current_thread")]
async fn cli_workbench_command_looks_up_registered_project_without_creating_it() {
    let registered =
        json!({"projects": [], "preferred_project": "demo", "terminal_available": true});
    let (port, requests) = serve([
        Reply::json("200 OK", json!([])),
        Reply::json("200 OK", registered.clone()),
        Reply::json("200 OK", json!([])),
        Reply::json("200 OK", registered),
        Reply::json("200 OK", json!([])),
        Reply::json(
            "200 OK",
            json!({"projects": [], "preferred_project": null, "terminal_available": true}),
        ),
    ]);

    let (result, output) = run_command(port, &["list", "--project", "demo"], b"", None).await;
    result.unwrap();
    assert_eq!(output["result"], json!([]));
    let request = next_request(&requests);
    assert_eq!(request.path, SESSIONS);
    assert!(request.headers.iter().any(|h| h.eq_ignore_ascii_case("x-user-id: 0")));

    let (result, output) = run_command(port, &["list"], b"", None).await;
    result.unwrap();
    assert_eq!(output["result"], json!([]));
    let request = next_request(&requests);
    assert_eq!(request.method, "GET");
    assert!(
        request.path.strip_prefix(PROJECT_LOOKUP).is_some_and(|directory| !directory.is_empty())
    );
    assert!(request.headers.iter().any(|h| h.eq_ignore_ascii_case("x-user-id: 0")));
    assert_eq!(next_request(&requests).path, SESSIONS);

    let (result, output) =
        run_command(port, &["list", "--directory", "/demo/project path"], b"", None).await;
    result.unwrap();
    assert_eq!(output["result"], json!([]));
    let request = next_request(&requests);
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, format!("{PROJECT_LOOKUP}%2Fdemo%2Fproject%20path"));
    assert_eq!(next_request(&requests).path, SESSIONS);

    let (result, output) = run_command(port, &["list", "--directory", "/missing"], b"", None).await;
    assert!(result.is_err());
    assert_eq!(output["error"]["code"], "not_found");
    let request = next_request(&requests);
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, format!("{PROJECT_LOOKUP}%2Fmissing"));
    assert!(requests.try_recv().is_err());
}

#[tokio::test(flavor = "current_thread")]
async fn cli_workbench_command_uses_active_desktop_gateway_for_implicit_connection() {
    let (port, requests) =
        serve([Reply::json("200 OK", json!([])), Reply::json("200 OK", json!([]))]);
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("gateway-client-bootstrap.json"),
        json!({
            "active_server_id": "desktop",
            "servers": [
                {"id": "other", "port": 1},
                {"id": "desktop", "port": port, "platform_id": "desktop-platform",
                    "company_id": "desktop-company", "user_id": "desktop-user", "skey": "desktop-key"}
            ]
        })
        .to_string(),
    )
    .unwrap();
    let config_path = directory.path().join("shiju.json");
    let base = ["shiju", "workbench", "list", "--project", "demo"];

    let (result, _) = run_cli(&base, b"", None, Some(&config_path)).await;
    result.unwrap();
    let request = next_request(&requests);
    assert_eq!(request.path, SESSIONS);
    for header in [
        "x-platform-id: desktop-platform",
        "x-company-id: desktop-company",
        "x-user-id: desktop-user",
        "authorization: bearer desktop-key",
    ] {
        assert!(request.headers.iter().any(|value| value.eq_ignore_ascii_case(header)));
    }

    let port = port.to_string();
    let mut explicit = base.to_vec();
    explicit.extend(["--port", &port, "--platform", "local", "--company", "local"]);
    let (result, _) = run_cli(&explicit, b"", None, Some(&config_path)).await;
    result.unwrap();
    let request = next_request(&requests);
    for header in ["x-platform-id: local", "x-company-id: local"] {
        assert!(request.headers.iter().any(|value| value.eq_ignore_ascii_case(header)));
    }
    assert!(
        !request
            .headers
            .iter()
            .any(|header| header.to_ascii_lowercase().starts_with("authorization:"))
    );
}

async fn run_command(
    port: u16,
    command: &[&str],
    input: &[u8],
    child: Option<OsString>,
) -> (anyhow::Result<()>, Value) {
    let port = port.to_string();
    let mut args = vec!["shiju", "workbench", "--port", port.as_str()];
    args.extend_from_slice(command);
    run_cli(&args, input, child, None).await
}

async fn run_cli(
    args: &[&str],
    input: &[u8],
    child: Option<OsString>,
    config_path: Option<&Path>,
) -> (anyhow::Result<()>, Value) {
    let cli = Cli::try_parse_from(args.iter().copied()).unwrap();
    let Commands::Workbench(args) = cli.command else { panic!("expected workbench command") };
    let mut output = Vec::new();
    let result = run_with_io(args, &mut Cursor::new(input), &mut output, child, config_path).await;
    (result, serde_json::from_slice(&output).unwrap())
}

async fn run(
    port: u16,
    command: &[&str],
    input: &[u8],
    child: Option<OsString>,
) -> (anyhow::Result<()>, Value) {
    let mut args = Vec::new();
    if child.is_none() {
        args.extend(["--user", "fixture-user", "--project", "demo"]);
    }
    args.extend_from_slice(command);
    run_command(port, &args, input, child).await
}

fn delivery_path() -> String {
    format!("{SESSIONS}/{SESSION_ID}/messages/{REQUEST_ID}")
}

fn message(state: &str, revision: u64, output: &str) -> Value {
    json!({
        "id": {"request_id": REQUEST_ID, "sender_user_id": "fixture-user", "target_session_id": SESSION_ID},
        "turn_id": "turn-a",
        "state": state,
        "manual_submission": state == "pending_submission",
        "revision": revision,
        "approval_request_id": null,
        "approval_history": [],
        "assistant_message_id": if state == "completed" { Some("assistant-a") } else { None },
        "output": output,
        "output_truncated": false,
        "error": null
    })
}

fn next_request(requests: &Receiver<RecordedRequest>) -> RecordedRequest {
    requests.recv_timeout(Duration::from_secs(2)).expect("missing gateway request")
}

enum Reply {
    Json { status: &'static str, body: Value },
    Accepted,
    DisconnectAfter(Duration),
}

impl Reply {
    fn json(status: &'static str, body: Value) -> Self {
        Self::Json { status, body }
    }
}

fn serve<const N: usize>(replies: [Reply; N]) -> (u16, Receiver<RecordedRequest>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (sent, received) = mpsc::channel();
    std::thread::spawn(move || {
        for reply in replies {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let request = read_request(&mut stream);
            let next_header = request
                .headers
                .iter()
                .filter_map(|h| h.split_once(':'))
                .find(|(k, _)| k.eq_ignore_ascii_case("x-vw-stream-request-id"))
                .map(|(_, v)| v.trim().to_owned())
                .unwrap_or_default();
            sent.send(request).unwrap();
            match reply {
                Reply::Json { status, body } => {
                    let body = body.to_string();
                    write!(
                        stream,
                        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len(),
                    ).unwrap();
                }
                Reply::Accepted => {
                    assert!(!next_header.is_empty());
                    let mut event = collaboration_snapshot("accepted");
                    event["request_id"] = json!(next_header);
                    event.as_object_mut().unwrap().remove("attempts");
                    event["changed_attempts"] = json!([]);
                    event["type"] = json!("chat.collaboration");
                    let body = format!("id: 1\ndata: {event}\n\n");
                    write!(stream,"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",body.len()).unwrap();
                }
                Reply::DisconnectAfter(duration) => std::thread::sleep(duration),
            }
        }
    });
    (port, received)
}

#[test]
fn acp_native_18_workbench_one_argument_roundtrip_and_rejections() {
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("unexpected");
    let raw = format!("模型 ' \" `touch {}` $(false)", marker.display());
    let selection = json!({"backend":"codex","values":[
        {"address":"model","value":raw},
        {"address":{"config":"quick mode"},"value":false}
    ]});
    let parse = |source: &str, payload: &str, extra: &[&str]| {
        let arg = format!("--acp-native-selection={}", URL_SAFE_NO_PAD.encode(payload));
        let cli = Cli::try_parse_from(
            ["shiju", "workbench", "start", "acp", "acp-codex", "--model-source", source, &arg]
                .into_iter()
                .chain(extra.iter().copied()),
        )
        .ok()?;
        let Commands::Workbench(args) = cli.command else { return None };
        let super::WorkbenchCommand::Start { target } = args.command else { return None };
        target.into_request(None, &mut Cursor::new(b"")).ok()
    };
    let payload = selection.to_string();
    let request = parse("cli-local", &payload, &[]).unwrap();
    assert_eq!(json!(request.acp.unwrap().acp_native_selection), selection);
    assert!(!marker.exists());
    assert!(parse("session-model", &payload, &[]).is_none());
    assert!(parse("cli-local", &payload, &["--model", "x"]).is_none());
    for invalid in [
        payload.replace("quick mode", "quick\\nmode"),
        payload.replace("\"backend\":", "\"backend\":\"other\",\"backend\":"),
        payload.replace(r#"{"config":"quick mode"}"#, r#""model""#),
        "bad".into(),
    ] {
        assert!(parse("cli-local", &invalid, &[]).is_none());
    }
}

fn projects() -> Reply {
    Reply::json(
        "200 OK",
        json!({"projects":[{"id":"demo","name":"Demo","directory":"/repo","sessions":[]}],"terminal_available":true}),
    )
}

fn collaboration_snapshot(status: &str) -> Value {
    json!({"parent_session_id":"p","parent_message_id":"m","run_id":"r","request_id":"req",
    "seq":1,"plan_version":1,"created_at_ms":1,"updated_at_ms":2,"status":status,
    "summary":"","actions":["stop"],"attempts":[]})
}

#[tokio::test]
async fn collab_32_rejects_before_dispatch() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let oversized = vec![b'a'; MAX_TEXT_BYTES as usize + 1];
    for (args, input) in [
        (vec!["collaborate", "start"], &b"text"[..]),
        (vec!["collaborate", "stop", "p", "--run-id", "r", "--expected-seq", "1"], b""),
        (vec!["collaborate", "start", "--yes"], oversized.as_slice()),
    ] {
        let (result, out) = run(port, &args, input, None).await;
        assert!(result.is_err());
        assert_eq!(out["error"]["code"], "invalid_request");
    }
    for args in [
        vec!["collaborate", "start", "--yes"],
        vec!["collaborate", "status", "p", "--run-id", "r"],
        vec!["collaborate", "wait", "p", "--run-id", "r"],
        vec!["collaborate", "stop", "p", "--run-id", "r", "--expected-seq", "1", "--yes"],
    ] {
        let child = json!({"port":port,"project_id":"demo","token":"fixture"});
        let (result, out) = run(port, &args, b"text", Some(child.to_string().into())).await;
        assert!(result.is_err());
        assert_eq!(out["error"]["code"], "unauthorized");
    }
    assert_eq!(listener.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
}

#[tokio::test]
async fn collab_32_project_conflict_only_looks_up_directory() {
    let (port, requests) = serve([Reply::json(
        "200 OK",
        json!({"projects":[],"preferred_project":"other","terminal_available":true}),
    )]);
    let (result, out) =
        run(port, &["--directory", "/other", "collaborate", "start", "--yes"], b"text", None).await;
    assert!(result.is_err());
    assert_eq!(out["error"]["code"], "invalid_request");
    assert!(next_request(&requests).path.starts_with(PROJECT_LOOKUP));
}

#[tokio::test]
async fn collab_32_replay_and_generated_request() {
    let (port, requests) = serve([
        projects(),
        Reply::Accepted,
        projects(),
        Reply::Accepted,
        projects(),
        Reply::Accepted,
    ]);
    let mut previous = None;
    for explicit in [true, true, false] {
        let mut args = vec!["collaborate", "start", "--yes"];
        if explicit {
            args.extend(["--request-id", "req", "--with-agent", "a", "--with-agent", "b"]);
        }
        let (result, out) = run(port, &args, b"task", None).await;
        result.unwrap();
        assert_eq!(out["result"]["parent_session_id"], "p");
        assert_eq!(out["result"]["run_id"], "r");
        assert_eq!(out["result"]["status"], "accepted");
        assert_eq!(next_request(&requests).method, "GET");
        let req = next_request(&requests);
        assert_eq!(req.path, "/v1/chat/collaboration/stream?directory=%2Frepo");
        assert_eq!(req.method, "POST");
        let intent = &req.body["options"]["collaboration"];
        assert_eq!(intent["body"], "task");
        if explicit {
            assert_eq!(out["result"]["request_id"], "req");
            assert_eq!(intent["selection"]["keys"], json!(["a", "b"]));
            if let Some(old) = &previous {
                assert_eq!(old, &req.body);
            }
            previous = Some(req.body);
        } else {
            assert!(uuid::Uuid::parse_str(out["result"]["request_id"].as_str().unwrap()).is_ok());
            assert_eq!(intent["mode"], "plan");
            assert!(intent.get("selection").is_none());
        }
    }
}

#[tokio::test]
async fn collab_32_status_wait_and_versioned_stop() {
    let (port, requests) = serve([
        projects(),
        Reply::json("200 OK", collaboration_snapshot("accepted")),
        projects(),
        Reply::json("200 OK", collaboration_snapshot("succeeded")),
        projects(),
        Reply::json("200 OK", collaboration_snapshot("accepted")),
        Reply::json("200 OK", collaboration_snapshot("cancelled")),
    ]);
    for (op, status) in [("status", "accepted"), ("wait", "succeeded"), ("stop", "cancelled")] {
        let mut args = vec!["collaborate", op, "p", "--run-id", "r"];
        if op == "stop" {
            args.extend(["--expected-seq", "1", "--yes"]);
        }
        let (result, out) = run(port, &args, b"", None).await;
        result.unwrap();
        assert_eq!(out["result"]["status"], status);
        assert_eq!(next_request(&requests).method, "GET");
        let detail = next_request(&requests);
        assert_eq!(detail.method, "GET");
        assert_eq!(detail.path, "/v1/session/p/collaborations/r?directory=%2Frepo");
    }
    let stop = next_request(&requests);
    assert_eq!(stop.method, "POST");
    assert_eq!(stop.path, "/v1/session/p/collaborations/r/stop?directory=%2Frepo");
    assert_eq!(stop.body, json!({"expected_seq":1}));
}

#[tokio::test]
async fn collab_32_foreign_or_stale_stop_and_timeout_only_read() {
    let (port, requests) = serve([
        projects(),
        Reply::json("403 Forbidden", json!({"error":"denied"})),
        projects(),
        Reply::json("200 OK", collaboration_snapshot("accepted")),
        projects(),
        Reply::DisconnectAfter(Duration::from_secs(2)),
    ]);
    for (args, code) in [
        (vec!["stop", "p", "--run-id", "r", "--expected-seq", "1", "--yes"], "unauthorized"),
        (vec!["stop", "p", "--run-id", "r", "--expected-seq", "2", "--yes"], "request_conflict"),
        (vec!["wait", "p", "--run-id", "r", "--timeout-secs", "1"], "timed_out"),
    ] {
        let mut command = vec!["collaborate"];
        command.extend(args);
        let (result, out) = run(port, &command, b"", None).await;
        assert!(result.is_err());
        assert_eq!(out["error"]["code"], code);
        for _ in 0..2 {
            assert_eq!(next_request(&requests).method, "GET");
        }
    }
}

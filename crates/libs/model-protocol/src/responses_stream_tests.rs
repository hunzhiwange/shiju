use super::{Decoder, LIMIT, Native, Output, RelayIdentity, decoded_body, event, response};
use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    http::{StatusCode, header::CONTENT_TYPE},
    routing::get,
};
use futures_util::{StreamExt, stream};
use serde_json::{Value, json};
use std::{io, time::Duration};
use tokio_util::sync::CancellationToken;

const TRAILER: &[u8] = b"data: [DONE]\n\ndata: \xff\n\n";
const INVALID: &str = "Unsupported or invalid upstream Responses conversion";

fn identity() -> RelayIdentity {
    RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session".into(),
        provider: "openai".into(),
        model: "selected".into(),
        generation: 1,
    }
}

fn decoder() -> Decoder {
    let identity = identity();
    Decoder::new(
        identity.model.clone(),
        Default::default(),
        false,
        Some(Native { identity, store: false, references: Default::default() }),
    )
}

fn snapshot(kind: &str, status: &str, id: &str) -> String {
    event(json!({
        "type": format!("response.{kind}"),
        "response": {"id": id, "object": "response", "status": status, "model": "upstream-model"},
    }))
}

fn terminal(status: &str) -> String {
    snapshot(status, status, "upstream")
}

fn wire(status: &str) -> String {
    let mut wire = snapshot("created", "in_progress", "upstream");
    wire.push_str(&event(json!({"type": "response.output_text.delta", "delta": "你好"})));
    wire.push_str(&terminal(status));
    wire
}

fn events(bytes: &[u8]) -> Vec<Value> {
    std::str::from_utf8(bytes)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| serde_json::from_str(data).unwrap())
        .collect()
}

async fn read_events(body: Body) -> Vec<Value> {
    events(&to_bytes(body, 16 * 1024).await.unwrap())
}

fn assert_terminal(frames: &[Value], status: &str) {
    assert_eq!(frames.len(), 3);
    assert_eq!(frames[0]["type"], "response.created");
    assert_eq!(frames[1]["type"], "response.output_text.delta");
    assert_eq!(frames[1]["delta"], "你好");
    assert_eq!(frames[2]["type"].as_str().unwrap(), format!("response.{status}"));
    assert_eq!(frames[2]["response"]["status"], status);
    assert_eq!(frames[2]["response"]["model"], "selected");
    assert_eq!(frames[2]["response"]["id"], frames[0]["response"]["id"]);
    assert_ne!(frames[2]["response"]["id"], "upstream");
}

#[tokio::test]
async fn native_responses_accept_terminal_frame_with_trailing_bytes_in_same_chunk() {
    for status in ["completed", "incomplete"] {
        let oversized = vec![b'x'; LIMIT + 1];
        for trailer in [TRAILER, b"data: [DONE]\n\n", b"data: \xff\n\n", oversized.as_slice()] {
            let mut bytes = wire(status).into_bytes();
            bytes.extend_from_slice(trailer);
            let chunks = stream::iter([Ok::<_, io::Error>(Bytes::from(bytes))]);
            let body = decoded_body(chunks, decoder(), CancellationToken::new());
            assert_terminal(&read_events(body).await, status);
        }
    }
}

#[tokio::test]
async fn native_responses_accept_fragmented_terminal_and_stop_polling_upstream() {
    let wire = wire("completed").replace('\n', "\r\n");
    let (last_byte, prefix) = wire.as_bytes().split_last().unwrap();
    let mut final_chunk = vec![*last_byte];
    final_chunk.extend_from_slice(TRAILER);
    let chunks = prefix.iter().map(|byte| Bytes::copy_from_slice(&[*byte])).collect::<Vec<_>>();
    let chunks = chunks.into_iter().chain([Bytes::from(final_chunk)]).map(Ok::<_, io::Error>);
    let upstream = stream::iter(chunks)
        .chain(stream::poll_fn(|_| panic!("polled upstream after the terminal frame")));
    let body = decoded_body(upstream, decoder(), CancellationToken::new());
    assert_terminal(&read_events(body).await, "completed");
}

#[tokio::test]
async fn native_responses_accept_metadata_with_a_null_error() {
    let metadata = event(json!({
        "type": "response.metadata",
        "response_id": "upstream",
        "sequence_number": 1,
        "metadata": {},
        "error": null,
    }));
    let bytes = snapshot("created", "in_progress", "upstream") + &metadata + &terminal("completed");
    let upstream = stream::iter([Ok::<_, io::Error>(Bytes::from(bytes))]);
    let body = decoded_body(upstream, decoder(), CancellationToken::new());
    let frames = read_events(body).await;

    assert_eq!(frames.len(), 3);
    assert_eq!(frames[1]["type"], "response.metadata");
    assert_eq!(frames[1]["response_id"], frames[0]["response"]["id"]);
    assert_eq!(frames[1]["error"], Value::Null);
    assert_eq!(frames[2]["type"], "response.completed");
}

#[tokio::test]
async fn native_responses_preserve_keepalive_without_forwarding_metadata_events() {
    let mut bytes = event(json!({"type": "ping"}));
    bytes.push_str(&snapshot("created", "in_progress", "upstream"));
    bytes.push_str(&event(json!({"type": "heartbeat"})));
    bytes.push_str(&event(json!({"type": "response.output_text.delta", "delta": "你好"})));
    bytes.push_str(&event(json!({"type": "keepalive"})));
    bytes.push_str(&terminal("completed"));
    let upstream = stream::iter([Ok::<_, io::Error>(Bytes::from(bytes))]);
    let body = decoded_body(upstream, decoder(), CancellationToken::new());
    let bytes = to_bytes(body, 16 * 1024).await.unwrap();
    let wire = std::str::from_utf8(&bytes).unwrap();

    assert_eq!(wire.matches(": keepalive\n\n").count(), 3);
    assert_terminal(&events(&bytes), "completed");
}

#[tokio::test]
async fn native_responses_reject_errors_before_a_valid_terminal() {
    let created = snapshot("created", "in_progress", "upstream");
    let failed = snapshot("failed", "failed", "upstream");
    let wrong_id = snapshot("completed", "completed", "another-response");
    let completed = terminal("completed");
    let non_null_error = event(json!({
        "type": "response.metadata",
        "response_id": "upstream",
        "error": {"code": "server_error"},
    }));
    let failed_keepalive = event(json!({"type": "ping", "error": {"code": "server_error"}}));
    let oversized = vec![b'x'; LIMIT + 1];
    let size_error = "Upstream Responses event or output exceeded the relay size limit";
    for (invalid, expected) in [
        (&b"data: \xff\n\n"[..], INVALID),
        (&b"data: [DONE]\n\n"[..], INVALID),
        (failed.as_bytes(), INVALID),
        (non_null_error.as_bytes(), INVALID),
        (failed_keepalive.as_bytes(), INVALID),
        (wrong_id.as_bytes(), INVALID),
        (oversized.as_slice(), size_error),
    ] {
        let mut bytes = created.as_bytes().to_vec();
        bytes.extend_from_slice(invalid);
        bytes.extend_from_slice(completed.as_bytes());
        let chunks = stream::iter([Ok::<_, io::Error>(Bytes::from(bytes))]);
        let body = decoded_body(chunks, decoder(), CancellationToken::new());
        let frames = read_events(body).await;
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0]["type"], "response.failed");
        assert_eq!(frames[0]["response"]["error"]["message"], expected);
    }
}

#[tokio::test]
async fn native_responses_report_truncation_and_transport_failure() {
    let wire = wire("completed");
    let partial = Bytes::copy_from_slice(&wire.as_bytes()[..wire.len() - 1]);
    for (transport_error, expected) in [
        (None, "Upstream Responses stream ended without a completion event"),
        (Some(io::Error::other("fixture read failed")), "Upstream Responses stream read failed"),
    ] {
        let chunks =
            stream::iter([Ok(partial.clone())].into_iter().chain(transport_error.map(Err)));
        let body = decoded_body(chunks, decoder(), CancellationToken::new());
        let frames = read_events(body).await;
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[2]["type"], "response.failed");
        assert_eq!(frames[2]["response"]["error"]["message"], expected);
    }
}

#[tokio::test]
async fn native_responses_stop_polling_upstream_on_cancellation() {
    let created = Bytes::from(snapshot("created", "in_progress", "upstream"));
    let upstream = stream::iter([Ok::<_, io::Error>(created)])
        .chain(stream::poll_fn(|_| panic!("polled upstream after cancellation")));
    let cancel = CancellationToken::new();
    let mut stream = decoded_body(upstream, decoder(), cancel.clone()).into_data_stream();
    let first = stream.next().await.unwrap().unwrap();
    assert_eq!(events(&first)[0]["type"], "response.created");
    cancel.cancel();
    assert!(stream.next().await.is_none());
}

#[tokio::test]
async fn native_responses_forward_terminal_through_loopback_http() {
    let mut bytes = wire("incomplete").into_bytes();
    bytes.extend_from_slice(TRAILER);
    let bytes = Bytes::from(bytes);
    let router = Router::new().route(
        "/responses",
        get(move || {
            let bytes = bytes.clone();
            async move { ([(CONTENT_TYPE, "Text/Event-Stream; charset=utf-8")], bytes) }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let upstream = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap()
        .get(format!("http://{address}/responses"))
        .send()
        .await
        .unwrap();
    let output = Output {
        identity: identity(),
        native: true,
        codex_chat: false,
        tool_names: Default::default(),
        streaming: true,
        store: false,
        references: Default::default(),
    };
    let downstream = response(upstream, output, CancellationToken::new()).await.unwrap();
    let status = downstream.status();
    let frames = read_events(downstream.into_body()).await;
    server.abort();
    let _ = server.await;
    assert_eq!(status, StatusCode::OK);
    assert_terminal(&frames, "incomplete");
}

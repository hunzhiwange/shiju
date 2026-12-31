use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::subscriber::{Interest, Subscriber};
use tracing::{Event, Metadata};

use crate::test_support;
use gateway_endpoint::{GatewayAuth, GatewayEndpoint};
use {
    vw_api_transport::id::COMPANY_ID_HEADER, vw_api_transport::id::PLATFORM_ID_HEADER,
    vw_api_transport::id::TenantScope,
};

#[derive(Clone, Default)]
struct CapturedEvents(Arc<Mutex<Vec<String>>>);

impl CapturedEvents {
    fn joined(&self) -> String {
        self.0.lock().expect("captured events").join("\n")
    }
}

impl Subscriber for CapturedEvents {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.target() == "vw_gateway_client"
    }

    fn new_span(&self, _span: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut visitor = EventVisitor::default();
        event.record(&mut visitor);
        self.0.lock().expect("captured events").push(visitor.fields.join(" "));
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}

    fn register_callsite(&self, metadata: &'static Metadata<'static>) -> Interest {
        if metadata.target() == "vw_gateway_client" {
            Interest::always()
        } else {
            Interest::never()
        }
    }

    fn clone_span(&self, id: &Id) -> Id {
        id.clone()
    }

    fn try_close(&self, _id: Id) -> bool {
        true
    }

    fn max_level_hint(&self) -> Option<tracing::metadata::LevelFilter> {
        Some(tracing::metadata::LevelFilter::TRACE)
    }
}

#[derive(Default)]
struct EventVisitor {
    fields: Vec<String>,
}

impl Visit for EventVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.fields.push(format!("{}={value:?}", field.name()));
    }
}

#[test]
fn directory_query_skips_blank_values() {
    assert!(super::directory_query(None).is_empty());
    assert!(super::directory_query(Some("   ")).is_empty());
    assert_eq!(
        super::directory_query(Some("/tmp/project")),
        vec![("directory".to_string(), "/tmp/project".to_string())]
    );
}

#[test]
fn apply_request_context_keeps_auth_and_selected_tenant_headers() {
    let tenant_scope = TenantScope::new("platform-east", "company-blue").expect("tenant scope");
    let endpoint = GatewayEndpoint::new("127.0.0.1", 1234)
        .with_auth(GatewayAuth { skey: Some("skey-1".to_string()) })
        .with_tenant_scope(tenant_scope);
    let request =
        super::apply_request_context(reqwest::Client::new().get("http://example.test"), &endpoint)
            .build()
            .expect("request");

    assert_eq!(request.headers()["authorization"].to_str().unwrap(), "Bearer skey-1");
    assert_eq!(request.headers()[PLATFORM_ID_HEADER].to_str().unwrap(), "platform-east");
    assert_eq!(request.headers()[COMPANY_ID_HEADER].to_str().unwrap(), "company-blue");
    assert!(!request.headers().contains_key("x-skey"));
}

#[test]
fn apply_request_context_ignores_blank_skey_but_keeps_default_tenant() {
    let endpoint = GatewayEndpoint::new("127.0.0.1", 1234)
        .with_auth(GatewayAuth { skey: Some(" ".to_string()) });
    let request =
        super::apply_request_context(reqwest::Client::new().get("http://example.test"), &endpoint)
            .build()
            .expect("request");

    assert!(!request.headers().contains_key("authorization"));
    assert!(!request.headers().contains_key("x-skey"));
    assert_eq!(request.headers()[PLATFORM_ID_HEADER], "10000");
    assert_eq!(request.headers()[COMPANY_ID_HEADER], "100000000");
}

#[test]
fn apply_request_context_without_credentials_leaves_only_tenant_headers() {
    let anonymous = GatewayEndpoint::new("127.0.0.1", 1234);
    let request =
        super::apply_request_context(reqwest::Client::new().get("http://example.test"), &anonymous)
            .build()
            .expect("request");
    assert!(!request.headers().contains_key("authorization"));
    assert!(!request.headers().contains_key("x-skey"));

    let empty_auth = GatewayEndpoint::new("127.0.0.1", 1234).with_auth(GatewayAuth::default());
    let request = super::apply_request_context(
        reqwest::Client::new().get("http://example.test"),
        &empty_auth,
    )
    .build()
    .expect("request");

    assert!(!request.headers().contains_key("authorization"));
    assert!(!request.headers().contains_key("x-skey"));
    assert_eq!(request.headers()[PLATFORM_ID_HEADER], "10000");
    assert_eq!(request.headers()[COMPANY_ID_HEADER], "100000000");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn apply_blocking_request_context_matches_async_headers() {
    let endpoint = GatewayEndpoint::new("127.0.0.1", 1234)
        .with_auth(GatewayAuth { skey: Some("skey-2".to_string()) });
    let request = super::apply_blocking_request_context(
        reqwest::blocking::Client::new().get("http://example.test"),
        &endpoint,
    )
    .build()
    .expect("request");

    assert_eq!(request.headers()["authorization"].to_str().unwrap(), "Bearer skey-2");
    assert_eq!(request.headers()[PLATFORM_ID_HEADER], "10000");
    assert_eq!(request.headers()[COMPANY_ID_HEADER], "100000000");
    assert!(!request.headers().contains_key("x-skey"));
}

#[tokio::test]
async fn parse_json_response_decodes_success_and_reports_decode_failures() {
    let server = test_support::server_raw(vec![
        (200, r#"{"ok":true}"#.to_string()),
        (200, "not-json".to_string()),
    ]);
    let endpoint = GatewayEndpoint::new("127.0.0.1", 0);
    let client = reqwest::Client::new();

    let response = client.get(format!("{}/ok", server.base_url())).send().await.unwrap();
    let value: Value = super::parse_json_response("GET", &endpoint, "/ok", response).await.unwrap();
    assert_eq!(value, json!({"ok": true}));
    let response = client.get(format!("{}/bad-json", server.base_url())).send().await.unwrap();
    let error = super::parse_json_response::<Value>("GET", &endpoint, "/bad-json", response)
        .await
        .unwrap_err();
    assert!(!error.trim().is_empty());

    assert_eq!(server.take_request().path, "/ok");
    assert_eq!(server.take_request().path, "/bad-json");
    server.join();
}

#[tokio::test]
async fn parse_json_response_delegates_non_success_status_to_gateway_error() {
    let server = test_support::server_raw(vec![(429, "retry later".to_string())]);
    let endpoint = GatewayEndpoint::new("127.0.0.1", 0);
    let response = reqwest::Client::new()
        .get(format!("{}/limited", server.base_url()))
        .send()
        .await
        .expect("response");

    let error = super::parse_json_response::<Value>("GET", &endpoint, "/limited", response)
        .await
        .expect_err("non-success response should fail");

    assert_eq!(error, "gateway request failed: 429 Too Many Requests retry later");
    assert_eq!(server.take_request().path, "/limited");
    server.join();
}

#[tokio::test]
async fn response_error_includes_status_and_body_when_present() {
    let server = test_support::server(vec![(500, json!({"error": "bad"}))]);
    let endpoint = GatewayEndpoint::new("127.0.0.1", 0);
    let response =
        reqwest::Client::new().get(format!("{}/failure", server.base_url())).send().await.unwrap();

    let error = super::response_error("GET", &endpoint, "/failure", response).await;

    assert!(error.contains("500 Internal Server Error"));
    assert!(error.contains("\"bad\""));
    assert_eq!(server.take_request().path, "/failure");
    server.join();
}

#[tokio::test(flavor = "current_thread")]
async fn gateway_http_logs_and_errors_redact_sensitive_payloads() {
    const REQUEST_TOKEN: &str = "request-token-sentinel-9fb3";
    const REQUEST_SKEY: &str = "request-skey-sentinel-c381";
    const REQUEST_PASSWORD: &str = "request-password-sentinel-819a";
    const RESPONSE_CREDENTIAL: &str = "response-credential-sentinel-a491";
    const RESPONSE_API_KEY: &str = "response-api-key-sentinel-d212";

    let captured = CapturedEvents::default();
    let _guard = tracing::subscriber::set_default(captured.clone());
    let endpoint = GatewayEndpoint::new("127.0.0.1", 0);
    super::log_request(
        "POST",
        &endpoint,
        "/v1/sensitive",
        &[("token".to_string(), REQUEST_TOKEN.to_string())],
        Some(&json!({
            "skey": REQUEST_SKEY,
            "nested": {"password": REQUEST_PASSWORD},
            "payload": "x".repeat(4_096),
        })),
    );

    let server = test_support::server(vec![(
        400,
        json!({
            "error": "invalid gateway input",
            "credential": RESPONSE_CREDENTIAL,
            "api_key": RESPONSE_API_KEY,
            "details": "y".repeat(4_096),
        }),
    )]);
    let response = reqwest::Client::new()
        .get(format!("{}/failure", server.base_url()))
        .send()
        .await
        .expect("response");
    let error = super::response_error("POST", &endpoint, "/v1/sensitive", response).await;
    let logs = captured.joined();

    for secret in
        [REQUEST_TOKEN, REQUEST_SKEY, REQUEST_PASSWORD, RESPONSE_CREDENTIAL, RESPONSE_API_KEY]
    {
        assert!(!logs.contains(secret), "secret leaked into logs: {secret}");
        assert!(!error.contains(secret), "secret leaked into error: {secret}");
    }
    assert!(error.contains("400 Bad Request"));
    assert!(error.contains("invalid gateway input"));
    assert!(logs.len() < 2_048, "logs should contain only bounded summaries");
    assert!(error.len() < 1_024, "returned errors should be bounded");

    assert_eq!(server.take_request().path, "/failure");
    server.join();
}

#[tokio::test]
async fn response_error_omits_body_segment_when_response_is_empty() {
    let server = test_support::server_raw(vec![(204, String::new())]);
    let endpoint = GatewayEndpoint::new("127.0.0.1", 0);
    let response =
        reqwest::Client::new().get(format!("{}/empty", server.base_url())).send().await.unwrap();

    let error = super::response_error("GET", &endpoint, "/empty", response).await;

    assert_eq!(error, "gateway request failed: 204 No Content");
    assert_eq!(server.take_request().path, "/empty");
    server.join();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn response_error_blocking_omits_body_segment_when_response_is_empty() {
    let server = test_support::server_raw(vec![(204, String::new())]);
    let endpoint = GatewayEndpoint::new("127.0.0.1", 0);
    let response = reqwest::blocking::Client::new()
        .get(format!("{}/empty", server.base_url()))
        .send()
        .unwrap();

    let error = super::response_error_blocking("GET", &endpoint, "/empty", response);

    assert_eq!(error, "gateway request failed: 204 No Content");
    assert_eq!(server.take_request().path, "/empty");
    server.join();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn response_error_blocking_includes_status_and_body_when_present() {
    let server = test_support::server(vec![(404, json!({"error": "missing"}))]);
    let endpoint = GatewayEndpoint::new("127.0.0.1", 0);
    let response = reqwest::blocking::Client::new()
        .get(format!("{}/missing", server.base_url()))
        .send()
        .unwrap();

    let error = super::response_error_blocking("GET", &endpoint, "/missing", response);

    assert!(error.contains("404 Not Found"));
    assert!(error.contains("\"missing\""));
    assert_eq!(server.take_request().path, "/missing");
    server.join();
}

#[tokio::test]
async fn transport_error_includes_underlying_connection_failure() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind unused port");
    let port = listener.local_addr().expect("local addr").port();
    drop(listener);
    let endpoint = GatewayEndpoint::new("127.0.0.1", port);
    let error = reqwest::Client::builder()
        .no_proxy()
        .build()
        .expect("build direct test client")
        .get(format!("{}/closed", endpoint.base_url()))
        .send()
        .await
        .expect_err("closed port should fail");

    let cause = std::error::Error::source(&error).expect("connection error source").to_string();
    let message = super::transport_error("GET", &endpoint, "/closed", error);
    assert!(message.contains(&cause));

    assert!(!message.trim().is_empty());
    assert!(super::is_gateway_unavailable_error(&message));
}

#[test]
fn gateway_unavailable_error_classifies_connection_failures_only() {
    assert!(super::is_gateway_unavailable_error("error sending request for url"));
    assert!(super::is_gateway_unavailable_error("connection refused"));
    assert!(super::is_gateway_unavailable_error("request timed out"));
    assert!(!super::is_gateway_unavailable_error("gateway request failed: 500"));
    assert!(!super::is_gateway_unavailable_error("invalid api key"));
}

#[test]
fn log_helpers_accept_empty_and_non_empty_request_metadata() {
    let endpoint = GatewayEndpoint::new(" ", 8080);

    super::log_request::<Value>("GET", &endpoint, "/v1/plain", &[], None);
    super::log_request(
        "POST",
        &endpoint,
        "/v1/json",
        &[("q".to_string(), "1".to_string())],
        Some(&json!({"x": 1})),
    );
    super::log_request_succeeded("GET", &endpoint, "/v1/git/command");
    super::log_request_succeeded("GET", &endpoint, "/v1/other");
}

#[tokio::test(flavor = "current_thread")]
async fn message_delta_conflict_remains_an_error_without_generic_failure_log() {
    let captured = CapturedEvents::default();
    let _guard = tracing::subscriber::set_default(captured.clone());
    let endpoint = GatewayEndpoint::new("127.0.0.1", 0);
    let server = test_support::server(vec![(409, json!({"error": "stale session message delta"}))]);
    let response = reqwest::Client::new()
        .patch(format!("{}/v1/session/test/ui/messages", server.base_url()))
        .send()
        .await
        .expect("response");
    let error =
        super::response_error("PATCH", &endpoint, "/v1/session/test/ui/messages", response).await;
    assert!(error.contains("409 Conflict"));
    let logs = captured.joined();
    assert!(logs.contains("gateway session message version conflict"));
    assert!(!logs.contains("gateway request returned non-success status"));
    assert_eq!(server.take_request().path, "/v1/session/test/ui/messages");
    server.join();
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn gateway_transport_reuses_pooled_keep_alive_connection_across_instances() {
    use std::io::{Read, Write};

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind keep-alive fixture");
    let port = listener.local_addr().expect("fixture addr").port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept single keep-alive connection");
        let mut paths = Vec::new();
        for body in [r#"{"seq":1}"#, r#"{"seq":2}"#] {
            let mut request = Vec::new();
            let mut buf = [0_u8; 512];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let read = stream.read(&mut buf).expect("read keep-alive request");
                assert!(read > 0, "expected second request on the same pooled connection");
                request.extend_from_slice(&buf[..read]);
            }
            let text = String::from_utf8_lossy(&request);
            let path = text
                .lines()
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .nth(1)
                .unwrap_or_default()
                .to_string();
            paths.push(path);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).expect("write keep-alive response");
            stream.flush().expect("flush keep-alive response");
        }
        paths
    });

    let endpoint = GatewayEndpoint::new("127.0.0.1", port);
    let first_transport = crate::GatewayTransport::new(endpoint.clone()).expect("first transport");
    let first: Value = first_transport.get_json("/pool/one", &[]).await.expect("first get");
    drop(first_transport);

    let second_transport = crate::GatewayTransport::new(endpoint).expect("second transport");
    let second: Value = second_transport.get_json("/pool/two", &[]).await.expect("second get");

    assert_eq!(first["seq"], 1);
    assert_eq!(second["seq"], 2);
    assert_eq!(server.join().expect("server thread"), vec!["/pool/one", "/pool/two"]);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn dynamic_host_and_restricted_streaming_clients_disable_redirects_while_standard_follows() {
    use std::io::{Read, Write};

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind redirect fixture");
    let port = listener.local_addr().expect("fixture addr").port();
    let server = std::thread::spawn(move || {
        for expected in 0..4 {
            let (mut stream, _) = listener.accept().expect("accept redirect test connection");
            let mut request = Vec::new();
            let mut buf = [0_u8; 512];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let read = stream.read(&mut buf).expect("read request");
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..read]);
            }
            let text = String::from_utf8_lossy(&request);
            let path = text
                .lines()
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .nth(1)
                .unwrap_or_default();
            let response = if path == "/redirect" {
                format!(
                    "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port}/target\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
            } else {
                assert_eq!(path, "/target", "unexpected request {expected}: {path}");
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_string()
            };
            stream.write_all(response.as_bytes()).expect("write response");
        }
    });

    let endpoint = GatewayEndpoint::new("127.0.0.1", port);
    let transport = crate::GatewayTransport::new(endpoint).expect("transport");
    let redirect_url = format!("http://127.0.0.1:{port}/redirect");

    let dynamic_resp =
        transport.dynamic_host_client().get(&redirect_url).send().await.expect("dynamic");
    assert_eq!(dynamic_resp.status(), reqwest::StatusCode::FOUND);

    let restricted_stream =
        crate::pooled_restricted_streaming_client(true).expect("restricted stream");
    let restricted_resp = restricted_stream.get(&redirect_url).send().await.expect("restricted");
    assert_eq!(restricted_resp.status(), reqwest::StatusCode::FOUND);

    let standard_resp = transport.client().get(&redirect_url).send().await.expect("standard");
    assert_eq!(standard_resp.status(), reqwest::StatusCode::OK);
    assert_eq!(standard_resp.text().await.expect("body"), "ok");

    // Loopback and remote pools both initialize cleanly.
    let _remote_transport =
        crate::GatewayTransport::new(GatewayEndpoint::new("gateway.example.test", 8080))
            .expect("remote transport");
    let _remote_stream = crate::pooled_streaming_client(false).expect("remote stream");
    let _remote_restricted =
        crate::pooled_restricted_streaming_client(false).expect("remote restricted");
    let _loopback_long = transport.long_running_client().expect("loopback long running");

    server.join().expect("redirect server finished");
}

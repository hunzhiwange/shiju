use serde_json::json;
use {
    vw_api_transport::id::COMPANY_ID_HEADER, vw_api_transport::id::PLATFORM_ID_HEADER,
    vw_api_transport::id::TenantScope,
};

use crate::test_support;

#[test]
fn git_requests_override_the_transport_timeout_for_five_minutes() {
    use reqwest::Method;
    use std::time::Duration;

    let server = test_support::server(vec![]);
    for (method, path) in [
        (Method::POST, "/v1/git/remote"),
        (Method::POST, "/v1/git/command"),
        (Method::GET, "/v1/projects/p/worktrees"),
        (Method::DELETE, "/v1/projects/p/git-worktrees/w"),
    ] {
        let request = server.client().json_request(method, path).build().unwrap();
        assert_eq!(request.timeout().copied(), Some(Duration::from_secs(300)), "{path}");
    }
    let other = server.client().json_request(Method::POST, "/v1/projects/resolve").build().unwrap();
    assert_eq!(other.timeout(), None);
    server.join();
}

fn assert_tenant_headers(
    request: &test_support::RecordedRequest,
    platform_id: &str,
    company_id: &str,
) {
    assert_eq!(request.header(PLATFORM_ID_HEADER), Some(platform_id));
    assert_eq!(request.header(COMPANY_ID_HEADER), Some(company_id));
}

#[tokio::test]
async fn request_helpers_cover_http_verbs_success_404_decode_and_error_paths() {
    let tenant_scope = TenantScope::new("platform-helpers", "company-helpers").expect("tenant");
    let server = test_support::server_with_tenant_scope(
        vec![
            (200, json!({"ok": "get"})),
            (200, json!({"ok": "post"})),
            (200, json!({"ok": "patch"})),
            (200, json!({"ok": "put"})),
            (204, json!(null)),
            (200, json!({"ok": "delete_json"})),
            (200, json!({"ok": "optional"})),
            (404, json!({"message": "missing"})),
            (500, json!({"message": "boom"})),
            (200, json!("not a number")),
        ],
        tenant_scope,
    );

    let get: serde_json::Value = server
        .client()
        .get_json("/helper/get", &[("q".to_string(), "one".to_string())])
        .await
        .expect("get");
    assert_eq!(get["ok"], "get");
    let post: serde_json::Value =
        server.client().post_json("/helper/post", &[], &json!({"a": 1})).await.expect("post");
    assert_eq!(post["ok"], "post");
    let patch: serde_json::Value =
        server.client().patch_json("/helper/patch", &[], &json!({"b": 2})).await.expect("patch");
    assert_eq!(patch["ok"], "patch");
    let put: serde_json::Value =
        server.client().put_json("/helper/put", &[], &json!({"c": 3})).await.expect("put");
    assert_eq!(put["ok"], "put");
    server.client().delete_empty("/helper/delete-empty", &[]).await.expect("delete empty");
    let deleted: serde_json::Value = server
        .client()
        .delete_json("/helper/delete-json", &[], &json!({"d": 4}))
        .await
        .expect("delete json");
    assert_eq!(deleted["ok"], "delete_json");
    let optional: Option<serde_json::Value> =
        server.client().get_json_with_404("/helper/optional", &[]).await.expect("optional");
    assert_eq!(optional.expect("some")["ok"], "optional");
    let missing: Option<serde_json::Value> =
        server.client().get_json_with_404("/helper/missing", &[]).await.expect("missing");
    assert!(missing.is_none());
    let status_error = server
        .client()
        .get_json::<serde_json::Value>("/helper/error", &[])
        .await
        .expect_err("status error");
    assert!(status_error.contains("gateway request failed: 500"));
    let decode_error = server
        .client()
        .get_json::<u64>("/helper/decode-error", &[])
        .await
        .expect_err("decode error");
    assert!(!decode_error.is_empty());

    let requests = (0..10).map(|_| server.take_request()).collect::<Vec<_>>();
    for request in &requests {
        assert_tenant_headers(request, "platform-helpers", "company-helpers");
    }
    assert_eq!(requests[0].path, "/helper/get?q=one");
    assert_eq!(requests[1].method, "POST");
    assert_eq!(requests[1].path, "/helper/post");
    assert_eq!(requests[1].body, json!({"a": 1}));
    assert_eq!(requests[2].method, "PATCH");
    assert_eq!(requests[2].body, json!({"b": 2}));
    assert_eq!(requests[3].method, "PUT");
    assert_eq!(requests[3].body, json!({"c": 3}));
    assert_eq!(requests[4].method, "DELETE");
    assert_eq!(requests[5].method, "DELETE");
    assert_eq!(requests[5].body, json!({"d": 4}));
    assert_eq!(requests[6].path, "/helper/optional");
    assert_eq!(requests[7].path, "/helper/missing");
    assert_eq!(requests[8].path, "/helper/error");
    assert_eq!(requests[9].path, "/helper/decode-error");
    server.join();
}

#[tokio::test]
async fn delete_empty_returns_status_and_response_body_on_failure() {
    let server = test_support::server(vec![(405, json!({"message": "delete denied"}))]);

    let error = server
        .client()
        .delete_empty("/helper/delete-denied", &[("force".to_string(), "false".to_string())])
        .await
        .expect_err("delete status error");

    assert!(error.contains("gateway request failed: 405"));
    assert!(error.contains("delete denied"));
    let request = server.take_request();
    assert_eq!(request.method, "DELETE");
    assert_eq!(request.path, "/helper/delete-denied?force=false");
    server.join();
}

#[tokio::test]
async fn get_json_with_404_maps_decode_and_non_not_found_errors() {
    let server = test_support::server_raw(vec![
        (200, "not-json".to_string()),
        (500, json!({"message": "gateway failed"}).to_string()),
    ]);

    let decode_error = server
        .client()
        .get_json_with_404::<serde_json::Value>("/helper/optional-decode", &[])
        .await
        .expect_err("optional response decode error");
    assert!(!decode_error.is_empty());

    let status_error = server
        .client()
        .get_json_with_404::<serde_json::Value>("/helper/optional-error", &[])
        .await
        .expect_err("non-404 status error");
    assert!(status_error.contains("gateway request failed: 500"));
    assert!(status_error.contains("gateway failed"));

    let requests = (0..2).map(|_| server.take_request()).collect::<Vec<_>>();
    assert_eq!(requests[0].path, "/helper/optional-decode");
    assert_eq!(requests[1].path, "/helper/optional-error");
    server.join();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn get_json_blocking_maps_success_status_error_and_decode_error() {
    let tenant_scope = TenantScope::new("platform-blocking", "company-blocking").expect("tenant");
    let server = test_support::server_with_tenant_scope(
        vec![
            (200, json!({"ok": true})),
            (500, json!({"message": "boom"})),
            (200, json!("not a bool")),
        ],
        tenant_scope,
    );

    let ok: serde_json::Value = super::get_json_blocking(
        server.client().endpoint(),
        "/blocking/ok",
        &[("mode".to_string(), "sync".to_string())],
    )
    .expect("blocking ok");
    assert_eq!(ok["ok"], true);
    let status_error = super::get_json_blocking::<serde_json::Value>(
        server.client().endpoint(),
        "/blocking/error",
        &[],
    )
    .expect_err("blocking status error");
    assert!(status_error.contains("gateway request failed: 500"));
    let decode_error =
        super::get_json_blocking::<bool>(server.client().endpoint(), "/blocking/decode", &[])
            .expect_err("blocking decode error");
    assert!(!decode_error.is_empty());

    let requests = (0..3).map(|_| server.take_request()).collect::<Vec<_>>();
    for request in &requests {
        assert_tenant_headers(request, "platform-blocking", "company-blocking");
    }
    assert_eq!(requests[0].path, "/blocking/ok?mode=sync");
    assert_eq!(requests[1].path, "/blocking/error");
    assert_eq!(requests[2].path, "/blocking/decode");
    server.join();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn get_json_blocking_reuses_pooled_keep_alive_connection() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind blocking keep-alive fixture");
    let port = listener.local_addr().expect("addr").port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept single connection");
        let mut paths = Vec::new();
        for body in [r#"{"n":1}"#, r#"{"n":2}"#] {
            let mut request = Vec::new();
            let mut buf = [0_u8; 512];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let read = stream.read(&mut buf).expect("read request");
                assert!(read > 0, "expected pooled blocking client to reuse TCP connection");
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
            stream.write_all(response.as_bytes()).expect("write response");
            stream.flush().expect("flush response");
        }
        paths
    });

    let endpoint = gateway_endpoint::GatewayEndpoint::new("127.0.0.1", port);
    let first: serde_json::Value =
        super::get_json_blocking(&endpoint, "/blocking-pool/1", &[]).expect("first blocking get");
    let second: serde_json::Value =
        super::get_json_blocking(&endpoint, "/blocking-pool/2", &[]).expect("second blocking get");

    assert_eq!(first["n"], 1);
    assert_eq!(second["n"], 2);
    assert_eq!(
        server.join().expect("blocking pool server"),
        vec!["/blocking-pool/1", "/blocking-pool/2"]
    );
}

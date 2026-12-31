use super::super::account_tests::{fixture, fixture_with_status};
use super::*;

#[tokio::test]
async fn shiju_model_token_exchanges_login_credential_without_request_body() {
    let (base, requests) = fixture(vec![
        serde_json::json!({
            "success": true,
            "data": {"key": "issued-model-key", "endpoint_url": MODEL_ENDPOINT}
        })
        .to_string(),
    ]);
    let client = ShijuAccountClient::with_base_urls(&base, &format!("{base}/sj/")).unwrap();
    let token = client.model_token("passport-key").await.unwrap();
    assert_eq!(token.key.expose(), "issued-model-key");
    assert_eq!(token.endpoint_url, MODEL_ENDPOINT);
    assert!(!format!("{token:?}").contains("issued-model-key"));
    let requests = requests.join().unwrap();
    assert!(requests[0].starts_with("PUT /sj/model/api/runtime/model-token HTTP/1.1\r\n"));
    assert!(requests[0].to_ascii_lowercase().contains("x-api-key: passport-key\r\n"));
    assert!(!requests[0].to_ascii_lowercase().contains("authorization:"));
    assert!(requests[0].ends_with("\r\n\r\n"));
}

#[tokio::test]
async fn shiju_model_token_defaults_missing_endpoint_and_rejects_untrusted_responses() {
    for (data, succeeds) in [
        (serde_json::json!({"key": "model-key"}), true),
        (
            serde_json::json!({"key": "model-key", "endpoint_url": "https://router.shiju.cloud/"}),
            true,
        ),
        (serde_json::json!({"key": ""}), false),
        (serde_json::json!({"key": "bad\nkey"}), false),
        (serde_json::json!({"key": "model-key", "endpoint_url": "https://evil.example/v1"}), false),
        (
            serde_json::json!({"key": "model-key", "endpoint_url": "http://router.shiju.cloud/v1"}),
            false,
        ),
    ] {
        let (base, requests) =
            fixture(vec![serde_json::json!({"success": true, "data": data}).to_string()]);
        let client = ShijuAccountClient::with_base_urls(&base, &base).unwrap();
        assert_eq!(client.model_token("passport-key").await.is_ok(), succeeds);
        requests.join().unwrap();
    }
}

#[tokio::test]
async fn shiju_model_token_preserves_auth_status_and_redacts_upstream_error_body() {
    for status in ["401 Unauthorized", "403 Forbidden", "302 Found", "500 Internal Server Error"] {
        let (base, requests) = fixture_with_status(vec![(
            status.to_string(),
            "passport-key issued-model-key sensitive upstream payload".to_string(),
        )]);
        let client = ShijuAccountClient::with_base_urls(&base, &base).unwrap();
        let error = client.model_token("passport-key").await.unwrap_err();
        assert_eq!(error.status().unwrap().as_u16(), status[..3].parse::<u16>().unwrap());
        assert!(!error.to_string().contains("passport-key"));
        assert!(!error.to_string().contains("issued-model-key"));
        assert!(!error.to_string().contains("payload"));
        requests.join().unwrap();
    }
}

#[tokio::test]
async fn shiju_no_redirect_http_is_reused_across_model_token_and_monthly_quota() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind keep-alive fixture");
    let addr = listener.local_addr().expect("fixture addr");
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept pooled no-redirect connection");
        let responses = [
            serde_json::json!({
                "success": true,
                "data": {"key": "issued-key", "endpoint_url": MODEL_ENDPOINT}
            })
            .to_string(),
            serde_json::json!({
                "code": 200,
                "data": {
                    "monthly_quota": 1000,
                    "monthly_used_quota": 250,
                    "monthly_reset_at": 1_800_000_000,
                    "quota_per_unit": 10.0
                }
            })
            .to_string(),
        ];
        let mut request_lines = Vec::new();
        for body in responses {
            let mut request = Vec::new();
            let mut buf = [0_u8; 512];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let read = stream.read(&mut buf).expect("read request");
                assert!(read > 0, "expected pooled no_redirect_http to reuse TCP connection");
                request.extend_from_slice(&buf[..read]);
            }
            let text = String::from_utf8_lossy(&request);
            request_lines.push(text.lines().next().unwrap_or_default().to_string());
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).expect("write response");
            stream.flush().expect("flush response");
        }
        request_lines
    });

    let base = format!("http://{addr}");
    let client = ShijuAccountClient::with_base_urls(&base, &format!("{base}/sj/")).unwrap();
    let token = client.model_token("passport-key").await.expect("model token");
    assert_eq!(token.key.expose(), "issued-key");

    let quota = client.monthly_quota("passport-key").await.expect("monthly quota");
    assert_eq!(quota.limit, 100.0);
    assert_eq!(quota.used, 25.0);
    assert_eq!(quota.remaining, Some(75.0));

    let lines = server.join().expect("server thread");
    assert_eq!(
        lines,
        vec![
            "PUT /sj/model/api/runtime/model-token HTTP/1.1",
            "GET /sj/model/api/runtime/model-usage?include_monthly_quota=true HTTP/1.1",
        ]
    );
}

#[tokio::test]
async fn shiju_monthly_quota_does_not_follow_redirects() {
    let (base, requests) = fixture_with_status(vec![(
        "302 Found".to_string(),
        r#"{"code":200,"data":{}}"#.to_string(),
    )]);
    let client = ShijuAccountClient::with_base_urls(&base, &base).unwrap();
    let err = client.monthly_quota("passport-key").await.expect_err("redirect must be rejected");
    assert_eq!(err.status(), None);
    let recorded = requests.join().unwrap();
    assert_eq!(recorded.len(), 1);
}

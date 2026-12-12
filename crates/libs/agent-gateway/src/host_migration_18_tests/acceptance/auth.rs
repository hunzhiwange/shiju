use super::*;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};

fn make_state_no_pairing() -> AppState {
    let provider: Arc<dyn Provider> = Arc::new(MockProvider::default());
    let memory: Arc<dyn Memory> = Arc::new(MockMemory);

    AppState {
        config: Arc::new(Mutex::new(Config::default())),
        provider,
        model: "test-model".into(),
        temperature: 0.0,
        mem: memory,
        auto_save: false,
        pairing: Arc::new(PairingGuard::new(false, &[])),
        trust_forwarded_headers: false,
        rate_limiter: Arc::new(GatewayRateLimiter::new(100, 100, 100)),
        idempotency_store: Arc::new(IdempotencyStore::new(Duration::from_secs(300), 1000)),
        observer: Arc::new(observer_backends::NoopObserver),
        tools_registry: Arc::new(Vec::new()),
        tools_registry_exec: Arc::new(Vec::new()),
        multimodal: agent_config::runtime::MultimodalConfig::default(),
        max_iterations: 10,
        event_tx: tokio::sync::broadcast::channel(16).0,
        session_query_engines: Default::default(),
        hook_runtime: None,
        channels: Default::default(),
    }
}

fn make_state_with_pairing(token: &str) -> AppState {
    let provider: Arc<dyn Provider> = Arc::new(MockProvider::default());
    let memory: Arc<dyn Memory> = Arc::new(MockMemory);

    AppState {
        config: Arc::new(Mutex::new(Config::default())),
        provider,
        model: "test-model".into(),
        temperature: 0.0,
        mem: memory,
        auto_save: false,
        pairing: Arc::new(PairingGuard::new(true, std::slice::from_ref(&token.to_string()))),
        trust_forwarded_headers: false,
        rate_limiter: Arc::new(GatewayRateLimiter::new(100, 100, 100)),
        idempotency_store: Arc::new(IdempotencyStore::new(Duration::from_secs(300), 1000)),
        observer: Arc::new(observer_backends::NoopObserver),
        tools_registry: Arc::new(Vec::new()),
        tools_registry_exec: Arc::new(Vec::new()),
        multimodal: agent_config::runtime::MultimodalConfig::default(),
        max_iterations: 10,
        event_tx: tokio::sync::broadcast::channel(16).0,
        session_query_engines: Default::default(),
        hook_runtime: None,
        channels: Default::default(),
    }
}

fn bearer_headers(token: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    let value = format!("Bearer {token}");
    headers.insert(header::AUTHORIZATION, HeaderValue::from_str(&value).unwrap());
    headers
}

#[test]
fn require_auth_pairing_disabled_always_allows() {
    let state = make_state_no_pairing();
    let headers = HeaderMap::new();
    let result = crate::api::auth::require_auth(&state, &headers);
    assert!(result.is_ok(), "配对禁用时：没有 token 的请求必须成功");
}

#[test]
fn require_auth_pairing_disabled_ignores_bearer_token() {
    let state = make_state_no_pairing();
    let headers = bearer_headers("some-random-token");
    let result = crate::api::auth::require_auth(&state, &headers);
    assert!(result.is_ok(), "配对禁用时：Bearer token 也必须通过");
}

#[test]
fn require_auth_valid_bearer_token_returns_ok() {
    let token = "valid-secret-token-abc123";
    let state = make_state_with_pairing(token);
    let headers = bearer_headers(token);
    let result = crate::api::auth::require_auth(&state, &headers);
    assert!(result.is_ok(), "有效的 Bearer token 必须被接受");
}

#[test]
fn require_auth_missing_token_returns_401() {
    let token = "secret-token-xyz";
    let state = make_state_with_pairing(token);
    let headers = HeaderMap::new();
    let result = crate::api::auth::require_auth(&state, &headers);
    let (status, json_body) = result.unwrap_err();
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "缺失 token 必须返回 HTTP 401，实际返回: {status}"
    );
    let body: serde_json::Value = json_body.0;
    assert!(body.get("error").is_some(), "401 响应体必须包含 'error' 字段");
    let msg = body["error"].as_str().unwrap_or("");
    assert!(!msg.is_empty(), "错误消息不能为空");
}

#[test]
fn require_auth_wrong_token_returns_401() {
    let token = "correct-token";
    let state = make_state_with_pairing(token);
    let headers = bearer_headers("wrong-token");
    let result = crate::api::auth::require_auth(&state, &headers);
    let (status, json_body) = result.unwrap_err();
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "错误的 token 必须返回 HTTP 401，实际返回: {status}"
    );
    let body: serde_json::Value = json_body.0;
    assert!(body.get("error").is_some(), "401 响应体必须包含 'error' 字段");
    let msg = body["error"].as_str().unwrap_or("");
    assert!(!msg.is_empty(), "错误消息不能为空");
}

#[test]
fn require_auth_malformed_auth_header_returns_401() {
    let token = "correct-token";
    let state = make_state_with_pairing(token);
    let mut headers = HeaderMap::new();
    headers.insert(header::AUTHORIZATION, HeaderValue::from_static("Token correct-token"));
    let result = crate::api::auth::require_auth(&state, &headers);
    let (status, json_body) = result.unwrap_err();
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "非 Bearer scheme 必须返回 HTTP 401，实际返回: {status}"
    );
    let body: serde_json::Value = json_body.0;
    assert!(body.get("error").is_some(), "401 响应体必须包含 'error' 字段");
}

#[test]
fn require_auth_empty_bearer_returns_401() {
    let token = "real-token";
    let state = make_state_with_pairing(token);
    let mut headers = HeaderMap::new();
    headers.insert(header::AUTHORIZATION, HeaderValue::from_static("Bearer "));
    let result = crate::api::auth::require_auth(&state, &headers);
    let (status, json_body) = result.unwrap_err();
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "空的 Bearer token 必须返回 HTTP 401，实际返回: {status}"
    );
    let body: serde_json::Value = json_body.0;
    assert!(body.get("error").is_some(), "401 响应体必须包含 'error' 字段");
}

use super::*;
use axum::Json;
use axum::body::to_bytes;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};

#[tokio::test]
async fn webhook_idempotency_skips_duplicate_provider_calls() {
    let provider_impl = Arc::new(MockProvider::default());
    let provider: Arc<dyn Provider> = provider_impl.clone();
    let memory: Arc<dyn Memory> = Arc::new(MockMemory);

    let state = AppState {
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
    };

    let mut headers = HeaderMap::new();
    headers.insert("X-Idempotency-Key", HeaderValue::from_static("abc-123"));

    let body = Ok(Json(WebhookBody { message: "hello".into() }));
    let first: Response = super::webhook::handle_webhook(
        State(state.clone()),
        test_connect_info(),
        headers.clone(),
        body,
    )
    .await
    .into_response();
    assert_eq!(first.status(), StatusCode::OK);

    let body = Ok(Json(WebhookBody { message: "hello".into() }));
    let second: Response = super::webhook::handle_webhook(
        State(state),
        test_connect_info(),
        headers,
        body,
    )
    .await
    .into_response();
    assert_eq!(second.status(), StatusCode::OK);

    let payload = to_bytes(second.into_body(), usize::MAX).await.unwrap();
    let parsed: serde_json::Value = serde_json::from_slice(&payload).unwrap();
    assert_eq!(parsed["status"], "duplicate");
    assert_eq!(parsed["idempotent"], true);

    assert_eq!(provider_impl.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn webhook_rejects_public_traffic_without_auth_layers() {
    let provider_impl = Arc::new(MockProvider::default());
    let provider: Arc<dyn Provider> = provider_impl;
    let memory: Arc<dyn Memory> = Arc::new(MockMemory);

    let state = AppState {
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
    };

    let body: Result<Json<WebhookBody>, JsonRejection> =
        Ok(Json(WebhookBody { message: "hello".into() }));
    let response: Response = super::webhook::handle_webhook(
        State(state),
        test_public_connect_info(),
        HeaderMap::new(),
        body,
    )
    .await
    .into_response();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn webhook_autosave_stores_distinct_keys_per_request() {
    let provider_impl = Arc::new(MockProvider::default());
    let provider: Arc<dyn Provider> = provider_impl.clone();

    let tracking_impl = Arc::new(TrackingMemory::default());
    let memory: Arc<dyn Memory> = tracking_impl.clone();

    let state = AppState {
        config: Arc::new(Mutex::new(Config::default())),
        provider,
        model: "test-model".into(),
        temperature: 0.0,
        mem: memory,
        auto_save: true,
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
    };

    let headers = HeaderMap::new();

    let body1 = Ok(Json(WebhookBody { message: "hello one".into() }));
    let first: Response = super::webhook::handle_webhook(
        State(state.clone()),
        test_connect_info(),
        headers.clone(),
        body1,
    )
    .await
    .into_response();
    assert_eq!(first.status(), StatusCode::OK);

    let body2 = Ok(Json(WebhookBody { message: "hello two".into() }));
    let second: Response = super::webhook::handle_webhook(
        State(state),
        test_connect_info(),
        headers,
        body2,
    )
    .await
    .into_response();
    assert_eq!(second.status(), StatusCode::OK);

    let keys = tracking_impl.keys.lock().clone();
    assert_eq!(keys.len(), 2);
    assert_ne!(keys[0], keys[1]);

    assert!(keys[0].starts_with("webhook_msg_"));
    assert!(keys[1].starts_with("webhook_msg_"));

    assert_eq!(provider_impl.calls.load(Ordering::SeqCst), 2);
}

#[test]
fn webhook_secret_hash_is_deterministic_and_nonempty() {
    let secret_a = generate_test_secret();
    let secret_b = generate_test_secret();

    let one = hash_webhook_secret(&secret_a);
    let two = hash_webhook_secret(&secret_a);

    let other = hash_webhook_secret(&secret_b);

    assert_eq!(one, two);

    assert_ne!(one, other);

    assert_eq!(one.len(), 64);
}

#[tokio::test]
async fn webhook_secret_hash_rejects_missing_header() {
    let provider_impl = Arc::new(MockProvider::default());
    let provider: Arc<dyn Provider> = provider_impl.clone();
    let memory: Arc<dyn Memory> = Arc::new(MockMemory);

    let secret = generate_test_secret();

    let state = AppState {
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
        channels: std::sync::Arc::new(parking_lot::Mutex::new(
            GatewayChannels {
                webhook_disabled: false,
                runtimes: Default::default(),
                webhook_secret_hash: Some(Arc::from(hash_webhook_secret(&secret))),
                qq: None,
                qq_webhook_enabled: false,
            },
        )),
    };

    let body: Result<Json<WebhookBody>, JsonRejection> =
        Ok(Json(WebhookBody { message: "hello".into() }));
    let response: Response = super::webhook::handle_webhook(
        State(state),
        test_connect_info(),
        HeaderMap::new(),
        body,
    )
    .await
    .into_response();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    assert_eq!(provider_impl.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn webhook_secret_hash_rejects_invalid_header() {
    let provider_impl = Arc::new(MockProvider::default());
    let provider: Arc<dyn Provider> = provider_impl.clone();
    let memory: Arc<dyn Memory> = Arc::new(MockMemory);

    let valid_secret = generate_test_secret();
    let wrong_secret = generate_test_secret();

    let state = AppState {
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
        channels: std::sync::Arc::new(parking_lot::Mutex::new(
            GatewayChannels {
                webhook_disabled: false,
                runtimes: Default::default(),
                webhook_secret_hash: Some(Arc::from(hash_webhook_secret(&valid_secret))),
                qq: None,
                qq_webhook_enabled: false,
            },
        )),
    };

    let mut headers = HeaderMap::new();
    headers.insert("X-Webhook-Secret", HeaderValue::from_str(&wrong_secret).unwrap());

    let body: Result<Json<WebhookBody>, JsonRejection> =
        Ok(Json(WebhookBody { message: "hello".into() }));
    let response: Response = super::webhook::handle_webhook(
        State(state),
        test_connect_info(),
        headers,
        body,
    )
    .await
    .into_response();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    assert_eq!(provider_impl.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn webhook_secret_hash_accepts_valid_header() {
    let provider_impl = Arc::new(MockProvider::default());
    let provider: Arc<dyn Provider> = provider_impl.clone();
    let memory: Arc<dyn Memory> = Arc::new(MockMemory);

    let secret = generate_test_secret();

    let state = AppState {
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
        channels: std::sync::Arc::new(parking_lot::Mutex::new(
            GatewayChannels {
                webhook_disabled: false,
                runtimes: Default::default(),
                webhook_secret_hash: Some(Arc::from(hash_webhook_secret(&secret))),
                qq: None,
                qq_webhook_enabled: false,
            },
        )),
    };

    let mut headers = HeaderMap::new();
    headers.insert("X-Webhook-Secret", HeaderValue::from_str(&secret).unwrap());

    let body: Result<Json<WebhookBody>, JsonRejection> =
        Ok(Json(WebhookBody { message: "hello".into() }));
    let response: Response = super::webhook::handle_webhook(
        State(state),
        test_connect_info(),
        headers,
        body,
    )
    .await
    .into_response();

    assert_eq!(response.status(), StatusCode::OK);

    assert_eq!(provider_impl.calls.load(Ordering::SeqCst), 1);
}

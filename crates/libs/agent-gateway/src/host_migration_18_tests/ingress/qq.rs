use super::*;
use axum::body::Bytes;
use axum::body::to_bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};

#[tokio::test]
async fn qq_webhook_returns_not_found_when_not_configured() {
    let provider: Arc<dyn Provider> = Arc::new(MockProvider::default());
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
        channels: std::sync::Arc::new(parking_lot::Mutex::new(
            GatewayChannels {
                webhook_disabled: false,
                runtimes: Default::default(),
                webhook_secret_hash: None,
                qq: None,
                qq_webhook_enabled: false,
            },
        )),
    };

    let response: Response = Box::pin(super::handlers::handle_qq_webhook(
        State(state),
        HeaderMap::new(),
        Bytes::from_static(br#"{"op":13,"d":{"plain_token":"p","event_ts":"1"}}"#),
    ))
    .await
    .into_response();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn qq_webhook_validation_returns_signed_challenge() {
    let provider_impl = Arc::new(MockProvider::default());
    let provider: Arc<dyn Provider> = provider_impl.clone();
    let memory: Arc<dyn Memory> = Arc::new(MockMemory);

    let qq =
        Arc::new(QQChannel::new("11111111".into(), "DG5g3B4j9X2KOErG".into(), vec!["*".into()]));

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
                webhook_secret_hash: None,
                qq: Some(qq),
                qq_webhook_enabled: true,
            },
        )),
    };

    let mut headers = HeaderMap::new();
    headers.insert("X-Bot-Appid", HeaderValue::from_static("11111111"));

    let response: Response = Box::pin(super::handlers::handle_qq_webhook(
        State(state),
        headers,
        Bytes::from_static(
            br#"{"op":13,"d":{"plain_token":"Arq0D5A61EgUu4OxUvOp","event_ts":"1725442341"}}"#,
        ),
    ))
    .await
    .into_response();

    assert_eq!(response.status(), StatusCode::OK);

    let payload = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let parsed: serde_json::Value = serde_json::from_slice(&payload).unwrap();

    assert_eq!(parsed["plain_token"], "Arq0D5A61EgUu4OxUvOp");

    assert_eq!(
        parsed["signature"],
        "87befc99c42c651b3aac0278e71ada338433ae26fcb24307bdc5ad38c1adc2d01bcfcadc0842edac85e85205028a1132afe09280305f13aa6909ffc2d652c706"
    );

    assert_eq!(provider_impl.calls.load(Ordering::SeqCst), 0);
}

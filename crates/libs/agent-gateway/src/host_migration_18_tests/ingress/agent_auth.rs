use super::*;
use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};

#[tokio::test]
async fn agent_endpoint_requires_bearer_token_when_pairing_enabled() {
    let provider_impl = Arc::new(MockProvider::default());
    let provider: Arc<dyn Provider> = provider_impl;

    let memory: Arc<dyn Memory> = Arc::new(MockMemory);

    let paired_token = "zc_test_token".to_string();

    let state = AppState {
        config: Arc::new(Mutex::new(Config::default())),
        provider,
        model: "test-model".into(),
        temperature: 0.0,
        mem: memory,
        auto_save: false,
        pairing: Arc::new(PairingGuard::new(true, std::slice::from_ref(&paired_token))),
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

    let body: Result<Json<AgentBody>, JsonRejection> =
        Ok(Json(AgentBody { message: "hello".into() }));

    let unauthorized: Response = super::agent::handle_agent(
        State(state),
        test_connect_info(),
        HeaderMap::new(),
        body,
    )
    .await
    .into_response();

    assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);
}

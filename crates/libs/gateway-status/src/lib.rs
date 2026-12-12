#![cfg(not(target_arch = "wasm32"))]

use agent_config::runtime_schema::ChannelsConfigExt;
use gateway_types::AppState;

pub type RequireAuth<S, C, H> = fn(
    &AppState<S, C, H>,
    &HeaderMap,
) -> Result<(), (axum::http::StatusCode, Json<serde_json::Value>)>;
use axum::{
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Json},
};

pub async fn handle_api_status<S, C, H>(
    State(state): State<AppState<S, C, H>>,
    headers: HeaderMap,
    require_auth: RequireAuth<S, C, H>,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers) {
        return e.into_response();
    }

    let config = state.config.lock().clone();

    let health = agent_health::snapshot();

    let mut channels = serde_json::Map::new();

    for (channel, present) in config.channels_config.channels() {
        channels.insert(channel.name().to_string(), serde_json::Value::Bool(present));
    }

    let body = serde_json::json!({
        "provider": config.default_provider,
        "model": state.model,
        "temperature": state.temperature,
        "uptime_seconds": health.uptime_seconds,
        "gateway_port": config.gateway.port,
        "locale": "en",
        "memory_backend": state.mem.name(),
        "auth_enabled": state.pairing.auth_enabled(),
        "active_skeys": state.pairing.active_skey_count(),
        "channels": channels,
        "health": health,
    });

    Json(body).into_response()
}

pub async fn handle_api_health<S, C, H>(
    State(state): State<AppState<S, C, H>>,
    headers: HeaderMap,
    require_auth: RequireAuth<S, C, H>,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers) {
        return e.into_response();
    }

    let snapshot = agent_health::snapshot();
    Json(serde_json::json!({"health": snapshot})).into_response()
}

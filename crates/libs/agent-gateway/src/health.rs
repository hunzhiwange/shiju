use gateway_types::AppState;
use axum::{
    extract::{ConnectInfo, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Json, Response},
};
use std::net::SocketAddr;

pub async fn handle_health<E: Clone + Send + Sync + 'static, C: Clone + Send + Sync + 'static, H: Clone + Send + Sync + 'static>(State(state): State<AppState<E, C, H>>) -> impl IntoResponse {
    let body = serde_json::json!({
        "status": "ok",
        "build_id": agent_health::runtime_build_id(),
        "auth_enabled": state.pairing.auth_enabled(),
        "active_skeys": state.pairing.active_skey_count(),
        "runtime": agent_health::snapshot_json(),
    });
    Json(body)
}

pub const PROMETHEUS_CONTENT_TYPE: &str = "text/plain; version=0.0.4; charset=utf-8";

pub async fn handle_metrics<E: Clone + Send + Sync + 'static, C: Clone + Send + Sync + 'static, H: Clone + Send + Sync + 'static>(
    State(state): State<AppState<E, C, H>>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if state.pairing.auth_enabled() {
        let skey = super::api::auth::extract_auth_skey(&headers).unwrap_or("");
        if !state.pairing.is_authenticated(skey) {
            return (
                StatusCode::UNAUTHORIZED,
                [(header::CONTENT_TYPE, PROMETHEUS_CONTENT_TYPE)],
                String::from("# unauthorized: provide Authorization: Bearer <skey> for /metrics\n"),
            )
                .into_response();
        }
    } else if !peer_addr.ip().is_loopback() {
        return (
            StatusCode::FORBIDDEN,
            [(header::CONTENT_TYPE, PROMETHEUS_CONTENT_TYPE)],
            String::from(
                "# metrics disabled for non-loopback clients when skey auth is disabled\n",
            ),
        )
            .into_response();
    }

    let body = if let Some(prom) = state
        .observer
        .as_ref()
        .as_any()
        .downcast_ref::<observer_prometheus::PrometheusObserver>(
    ) {
        prom.encode()
    } else {
        String::from(
            "# Prometheus backend not enabled. Set [observability] backend = \"prometheus\" in config.\n",
        )
    };

    (StatusCode::OK, [(header::CONTENT_TYPE, PROMETHEUS_CONTENT_TYPE)], body).into_response()
}

#[cfg(test)]
#[path = "health_tests.rs"]
mod health_tests;

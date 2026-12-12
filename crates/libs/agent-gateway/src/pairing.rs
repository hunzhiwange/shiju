use gateway_types::RATE_LIMIT_WINDOW_SECS;
use gateway_types::AppState;
use agent_config::runtime::Config;
use agent_config::runtime_schema::save_config;
use gateway_pairing::pairing::PairingGuard;
use anyhow::Context;
use axum::{
    extract::{ConnectInfo, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json},
};
use parking_lot::Mutex;
use std::net::SocketAddr;
use std::sync::Arc;

pub async fn handle_pair<S, C, H>(
    State(state): State<AppState<S, C, H>>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let rate_key = crate::client_address::client_key_from_request(
        Some(peer_addr),
        &headers,
        state.trust_forwarded_headers,
    );

    if !state.rate_limiter.allow_pair(&rate_key) {
        tracing::warn!("/pair rate limit exceeded");
        let err = serde_json::json!({
            "error": "Too many pairing requests. Please retry later.",
            "retry_after": RATE_LIMIT_WINDOW_SECS,
        });
        return (StatusCode::TOO_MANY_REQUESTS, Json(err));
    }

    let code = headers.get("X-Pairing-Code").and_then(|v| v.to_str().ok()).unwrap_or("");

    match state.pairing.try_pair(code, &rate_key).await {
        Ok(Some(token)) => {
            tracing::info!("🔐 New client paired successfully");

            if let Err(err) = persist_pairing_tokens(state.config.clone(), &state.pairing).await {
                tracing::error!("🔐 Pairing succeeded but token persistence failed: {err:#}");
                let body = serde_json::json!({
                    "paired": true,
                    "persisted": false,
                    "token": token,
                    "message": "Paired for this process, but failed to persist token to the system config database. Check database access permissions.",
                });
                return (StatusCode::OK, Json(body));
            }

            let body = serde_json::json!({
                "paired": true,
                "persisted": true,
                "token": token,
                "message": "Save this token — use it as Authorization: Bearer <token>"
            });
            (StatusCode::OK, Json(body))
        }
        Ok(None) => {
            tracing::warn!("🔐 Pairing attempt with invalid code");
            let err = serde_json::json!({"error": "Invalid pairing code"});
            (StatusCode::FORBIDDEN, Json(err))
        }
        Err(lockout_secs) => {
            tracing::warn!(
                "🔐 Pairing locked out — too many failed attempts ({lockout_secs}s remaining)"
            );
            let err = serde_json::json!({
                "error": format!("Too many failed attempts. Try again in {lockout_secs}s."),
                "retry_after": lockout_secs
            });
            (StatusCode::TOO_MANY_REQUESTS, Json(err))
        }
    }
}

pub async fn handle_pair_code<S, C, H>(
    State(state): State<AppState<S, C, H>>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
) -> impl IntoResponse {
    if !peer_addr.ip().is_loopback() {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "pairing bootstrap is only available from loopback clients"
            })),
        )
            .into_response();
    }

    Json(serde_json::json!({
        "require_pairing": state.pairing.require_pairing(),
        "paired": state.pairing.is_paired(),
        "pairing_code": if state.pairing.require_pairing() {
            state.pairing.ensure_pairing_code()
        } else {
            None
        },
    }))
    .into_response()
}

pub async fn persist_pairing_tokens(
    config: Arc<Mutex<Config>>,
    pairing: &PairingGuard,
) -> anyhow::Result<()> {
    let paired_tokens = pairing.tokens();

    let mut updated_cfg = { config.lock().clone() };

    updated_cfg.gateway.paired_tokens = paired_tokens;

    save_config(&updated_cfg)
        .await
        .context("Failed to persist paired tokens to the system config database")?;

    *config.lock() = updated_cfg;

    Ok(())
}

#[cfg(test)]
#[path = "pairing_tests.rs"]
mod pairing_tests;

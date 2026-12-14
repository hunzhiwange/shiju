use gateway_types::AppState;
use axum::{
    http::{HeaderMap, StatusCode},
    response::Json,
};

pub use gateway_types::auth::extract_auth_skey;
#[cfg(test)]
fn extract_bearer_token(headers: &HeaderMap) -> Option<&str> {
    extract_auth_skey(headers)
}

pub fn require_auth<S, C, H>(
    state: &AppState<S, C, H>,
    headers: &HeaderMap,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    require_pairing_auth(&state.pairing, headers)
}

pub fn require_pairing_auth(
    pairing: &gateway_pairing::pairing::PairingGuard,
    headers: &HeaderMap,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if !pairing.auth_enabled() {
        return Ok(());
    }

    let skey = extract_auth_skey(headers).unwrap_or("");
    if pairing.is_authenticated(skey) {
        Ok(())
    } else {
        Err((
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "error": "Unauthorized — send a valid skey as Authorization: Bearer <skey>"
            })),
        ))
    }
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod auth_tests;

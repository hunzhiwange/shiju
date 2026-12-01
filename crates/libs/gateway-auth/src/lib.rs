//! Compatibility routes for existing gateway API-key clients.

#![cfg(not(target_arch = "wasm32"))]

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, rejection::JsonRejection},
    http::{HeaderValue, header::CACHE_CONTROL},
    middleware::map_response,
    response::Response,
    routing::put,
};
use gateway_provider::{
    API_KEY_METHOD_ID, ConnectionAction, ConnectionHost, ConnectionReply, ScopedConnectionRequest,
};
use gateway_types::ApiError;
use model_types::{ProviderConnectRequest, ProviderConnectResult};
use serde::Deserialize;

pub fn router<S, H>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    H: ConnectionHost,
{
    Router::new()
        .route("/auth/{provider_id}", put(auth_set::<H>).delete(auth_remove::<H>))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(map_response(|mut response: Response| async move {
            response.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
            response
        }))
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum LegacyApiKey {
    Api { key: String },
}

async fn auth_set<H: ConnectionHost>(
    scope: ScopedConnectionRequest<H>,
    Path(provider_id): Path<String>,
    body: Result<Json<serde_json::Value>, JsonRejection>,
) -> Result<Json<bool>, ApiError> {
    let Json(info) = body.map_err(|error| ApiError {
        status: error.status(),
        message: "invalid provider credentials".into(),
    })?;
    if matches!(info.get("type").and_then(serde_json::Value::as_str), Some("oauth" | "wellknown")) {
        return Err(ApiError::not_implemented("unsupported legacy provider credential type"));
    }
    let LegacyApiKey::Api { key } = serde_json::from_value(info).map_err(|_| ApiError {
        status: axum::http::StatusCode::UNPROCESSABLE_ENTITY,
        message: "invalid provider credentials".into(),
    })?;
    let action = ConnectionAction::Connect {
        request: ProviderConnectRequest {
            provider_id,
            method_id: API_KEY_METHOD_ID.into(),
            input: serde_json::json!({ "key": key }),
        },
        select: true,
    };
    match H::connection_request(scope.0, action).await? {
        ConnectionReply::Connect(ProviderConnectResult::Connected { .. }) => Ok(Json(true)),
        _ => Err(ApiError::internal("invalid connection response")),
    }
}

async fn auth_remove<H: ConnectionHost>(
    scope: ScopedConnectionRequest<H>,
    Path(provider_id): Path<String>,
) -> Result<Json<bool>, ApiError> {
    match H::connection_request(scope.0, ConnectionAction::RemoveApiKey(provider_id)).await? {
        ConnectionReply::Removed(removed) => Ok(Json(removed)),
        _ => Err(ApiError::internal("invalid disconnect response")),
    }
}

#[cfg(test)]
mod auth_tests;

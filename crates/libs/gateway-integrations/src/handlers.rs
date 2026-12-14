use crate::{IntegrationCredentialsUpdateBody, IntegrationsHost};
use agent_config::runtime::save_config;

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json as JsonResponse},
};

pub async fn handle_api_integrations<H: IntegrationsHost>(
    State(state): State<H::State>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = H::require_auth(&state, &headers) {
        return e.into_response();
    }

    let config = H::config(&state).lock().clone();
    let entries = agent_integrations::registry::all_integrations();

    let integrations: Vec<serde_json::Value> = entries
        .iter()
        .map(|entry| {
            let status = (entry.status_fn)(&config);
            serde_json::json!({
                "name": entry.name,
                "description": entry.description,
                "category": entry.category,
                "status": status,
            })
        })
        .collect();

    JsonResponse(serde_json::json!({"integrations": integrations})).into_response()
}

pub async fn handle_api_integrations_settings<H: IntegrationsHost>(
    State(state): State<H::State>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = H::require_auth(&state, &headers) {
        return e.into_response();
    }

    let config = H::config(&state).lock().clone();
    let payload = H::build_integration_settings_payload(&config);
    JsonResponse(payload).into_response()
}

pub async fn handle_api_integration_credentials_put<H: IntegrationsHost>(
    State(state): State<H::State>,
    headers: HeaderMap,
    Path(id): Path<String>,
    JsonResponse(body): JsonResponse<IntegrationCredentialsUpdateBody>,
) -> impl IntoResponse {
    if let Err(e) = H::require_auth(&state, &headers) {
        return e.into_response();
    }

    let current = H::config(&state).lock().clone();
    let current_revision = H::config_revision(&current);

    if let Some(revision) = body.revision.as_deref()
        && revision != current_revision {
            return (
                StatusCode::CONFLICT,
                JsonResponse(serde_json::json!({
                    "error": "Integration settings are out of date. Refresh and retry.",
                    "revision": current_revision,
                })),
            )
                .into_response();
        }

    let updated = match H::apply_integration_credentials_update(
        &current,
        &id,
        &body.fields,
    ) {
        Ok(config) => config,
        Err(error) if error.starts_with("Unknown integration id:") => {
            return (StatusCode::NOT_FOUND, JsonResponse(serde_json::json!({ "error": error })))
                .into_response();
        }
        Err(error) if error.starts_with("Unsupported field") => {
            return (StatusCode::BAD_REQUEST, JsonResponse(serde_json::json!({ "error": error })))
                .into_response();
        }
        Err(error) if error.starts_with("Invalid integration config update:") => {
            return (StatusCode::BAD_REQUEST, JsonResponse(serde_json::json!({ "error": error })))
                .into_response();
        }
        Err(error) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                JsonResponse(serde_json::json!({ "error": error })),
            )
                .into_response();
        }
    };

    let updated_revision = H::config_revision(&updated);

    if updated_revision == current_revision {
        return JsonResponse(serde_json::json!({
            "status": "ok",
            "revision": updated_revision,
            "unchanged": true,
        }))
        .into_response();
    }

    if let Err(error) = save_config(&updated).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            JsonResponse(serde_json::json!({"error": format!("Failed to save config: {error}")})),
        )
            .into_response();
    }

    *H::config(&state).lock() = updated;

    JsonResponse(serde_json::json!({
        "status": "ok",
        "revision": updated_revision,
    }))
    .into_response()
}

use super::host::{ConfigHost, InstanceQuery};
use axum::{
    Json, Router,
    extract::{Extension, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::get,
};
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;
use vw_api_transport::id::TenantScope;

use agent_config::runtime as config;
use agent_config::runtime_schema::{save_config, validate_config};
use gateway_types::ApiError;
use agent_provider as provider;

pub fn router<S, H: ConfigHost>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route("/config", get(config_get::<H>).patch(config_patch::<H>))
        .route("/config/providers", get(config_providers::<H>))
}

pub fn stateful_router<H: ConfigHost>() -> Router<H::State> {
    Router::new()
        .route("/config", get(config_get_stateful::<H>).patch(config_patch_stateful::<H>))
        .route("/config/providers", get(config_providers::<H>))
}

fn public_config_value<H: ConfigHost>(config: &config::Config) -> Result<Value, serde_json::Error> {
    let mut public = config.clone();
    let masked = H::mask_sensitive_fields(config);
    public.channels_config.wecom = masked.channels_config.wecom;
    public.channels_config.wecom_webhook = masked.channels_config.wecom_webhook;
    public.channels_config.qq_instances = masked.channels_config.qq_instances;
    public.channels_config.wecom_instances = masked.channels_config.wecom_instances;
    public.channels_config.wechat_instances = masked.channels_config.wechat_instances;
    serde_json::to_value(public)
}

pub async fn config_get<H: ConfigHost>(
    Extension(tenant): Extension<TenantScope>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    if !has_explicit_directory(&query, &headers) {
        let cfg = config::get_global_for_tenant(&tenant)
            .await
            .map_err(|error| ApiError::bad_request(error.to_string()))?;
        return Ok(Json(
            public_config_value::<H>(&cfg)
                .map_err(|error| ApiError::internal(error.to_string()))?,
        ));
    }

    let dir = H::resolve_directory(&query, &headers);
    let project_root = PathBuf::from(&dir);
    let cfg = H::with_instance(dir, move || {
        Box::pin(async move {
            config::get_project_for_tenant(&tenant, &project_root)
                .await
                .map_err(|error| ApiError::bad_request(error.to_string()))
        })
    })
    .await?;
    Ok(Json(public_config_value::<H>(&cfg).map_err(|e| ApiError::internal(e.to_string()))?))
}

pub async fn config_patch<H: ConfigHost>(
    Extension(tenant): Extension<TenantScope>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(patch): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let (next, _) = apply_config_patch::<H>(&tenant, &query, &headers, patch).await?;
    Ok(Json(public_config_value::<H>(&next).map_err(|e| ApiError::internal(e.to_string()))?))
}

pub async fn config_get_stateful<H: ConfigHost>(
    tenant: Extension<TenantScope>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    config_get::<H>(tenant, Query(query), headers).await
}

pub async fn config_patch_stateful<H: ConfigHost>(
    tenant: Extension<TenantScope>,
    State(state): State<H::State>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(patch): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let (next, updates_active_config) =
        apply_config_patch::<H>(&tenant, &query, &headers, patch).await?;
    let response =
        public_config_value::<H>(&next).map_err(|e| ApiError::internal(e.to_string()))?;

    if updates_active_config {
        H::pairing(&state).update_from_skeys(next.gateway.auth_enabled, &next.gateway.skeys);
        *H::config(&state).lock() = next;
    }

    Ok(Json(response))
}

pub async fn apply_config_patch<H: ConfigHost>(
    tenant: &TenantScope,
    query: &InstanceQuery,
    headers: &HeaderMap,
    patch: Value,
) -> Result<(config::Config, bool), ApiError> {
    let updates_active_config = !has_explicit_directory(query, headers);
    if updates_active_config {
        config::update_global_for_tenant(tenant, patch)
            .await
            .map_err(|error| ApiError::bad_request(error.to_string()))?;
        let next = config::get_global_for_tenant(tenant)
            .await
            .map_err(|error| ApiError::bad_request(error.to_string()))?;
        return Ok((next, true));
    }

    let dir = H::resolve_directory(query, headers);
    let project_root = PathBuf::from(&dir);
    let tenant = tenant.clone();
    let next = H::with_instance(dir, move || {
        Box::pin(async move {
            config::update_project_for_tenant(&tenant, &project_root, patch)
                .await
                .map_err(|error| ApiError::bad_request(error.to_string()))
        })
    })
    .await?;
    Ok((next, false))
}

pub fn has_explicit_directory(query: &InstanceQuery, headers: &HeaderMap) -> bool {
    query.directory.as_deref().is_some_and(|value| !value.trim().is_empty())
        || headers
            .get("x-directory")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| !value.trim().is_empty())
}

#[derive(Debug, Serialize)]
pub struct ConfigProvidersResponse {
    pub providers: Vec<provider::provider::Info>,
    pub default: std::collections::HashMap<String, String>,
}

pub async fn config_providers<H: ConfigHost>(
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<ConfigProvidersResponse>, ApiError> {
    let dir = H::resolve_directory(&query, &headers);
    let result = H::with_instance(dir, move || {
        Box::pin(async move {
            let providers = H::list_providers()
                .await
                .map_err(|error| ApiError::internal(error.to_string()))?;
            let mut out = Vec::new();
            let mut defaults = std::collections::HashMap::new();
            for p in providers.values() {
                out.push(p.clone());
                let models =
                    provider::provider::sort(p.models.values().cloned().collect::<Vec<_>>());
                if let Some(m) = models.first() {
                    defaults.insert(p.id.clone(), m.id.clone());
                }
            }
            Ok(ConfigProvidersResponse { providers: out, default: defaults })
        })
    })
    .await?;
    Ok(Json(result))
}

pub async fn handle_api_config_get<H: ConfigHost>(
    State(state): State<H::State>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = H::require_auth(&state, &headers) {
        return e.into_response();
    }

    let mut config = H::config(&state).lock().clone();
    config.gateway.skeys = match config::load_gateway_skeys_for_tenant(&tenant).await {
        Ok(skeys) => skeys,
        Err(error) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(
                    serde_json::json!({"error": format!("Failed to load gateway skeys: {error}")}),
                ),
            )
                .into_response();
        }
    };

    let masked_config = H::mask_sensitive_fields(&config);

    let toml_str = match toml::to_string_pretty(&masked_config) {
        Ok(s) => s,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": format!("Failed to serialize config: {e}")})),
            )
                .into_response();
        }
    };

    Json(serde_json::json!({
        "format": "toml",
        "content": toml_str,
    }))
    .into_response()
}

pub async fn handle_api_config_put<H: ConfigHost>(
    State(state): State<H::State>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    if let Err(e) = H::require_auth(&state, &headers) {
        return e.into_response();
    }

    let incoming_toml: toml::Value = match toml::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"error": format!("Invalid TOML: {e}")})),
            )
                .into_response();
        }
    };

    let incoming: config::Config = match incoming_toml.try_into() {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"error": format!("Invalid TOML: {e}")})),
            )
                .into_response();
        }
    };

    let current_config = H::config(&state).lock().clone();

    let mut new_config = H::hydrate_config_for_save(incoming, &current_config);
    let runtime_auth_enabled = new_config.gateway.auth_enabled;

    if let Err(error) = config::validate_config_update(&current_config, &new_config) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": format!("Invalid config: {error}")})),
        )
            .into_response();
    }

    for key in current_config.agents.keys() {
        let builtin = config_agent::builtin_agent_spec(key).is_some()
            || acp_agent_registry::agent_registry::built_in_backend_for_profile(key).is_some();
        if builtin && !new_config.agents.contains_key(key) {
            return (
                StatusCode::BAD_REQUEST,
                Json(
                    serde_json::json!({"error": format!("builtin agent {key} cannot be deleted")}),
                ),
            )
                .into_response();
        }
    }

    if let Err(e) = validate_config(&new_config) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": format!("Invalid config: {e}")})),
        )
            .into_response();
    }

    let hook_candidate = match H::build_hook_candidate(&state, &new_config) {
        Ok(candidate) => candidate,
        Err(e) => {
            return (StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": format!("Failed to build hook runtime: {e}")})))
                .into_response();
        }
    };

    if let Err(e) =
        config::replace_gateway_skeys_for_tenant(&tenant, &new_config.gateway.skeys).await
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": format!("Failed to save gateway skeys: {e}")})),
        )
            .into_response();
    }
    new_config.gateway.skeys = match config::load_gateway_skeys_for_tenant(&tenant).await {
        Ok(skeys) => skeys,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": format!("Failed to load gateway skeys: {e}")})),
            )
                .into_response();
        }
    };
    let runtime_skeys = new_config.gateway.skeys.clone();

    if let Err(e) = save_config(&new_config).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": format!("Failed to save config: {e}")})),
        )
            .into_response();
    }

    H::publish_hook_candidate(&state, hook_candidate);
    *H::config(&state).lock() = new_config;
    H::invalidate_session_query_engines(&state).await;
    H::pairing(&state).update_from_skeys(runtime_auth_enabled, &runtime_skeys);

    Json(serde_json::json!({"status": "ok"})).into_response()
}

//! Native application-provider HTTP routes.
#![cfg(not(target_arch = "wasm32"))]
use app_provider_services::AppProviderStore;
use agent_database::GlobalDatabase;
use axum::{Extension, Json, Router, extract::{DefaultBodyLimit, Path, rejection::JsonRejection}, http::StatusCode, response::{IntoResponse, Response}, routing::get};
use vw_api_app_identity::AppId;
use vw_api_app_provider_base::AppProviderWrite;
use vw_api_transport::id::TenantScope;
mod authorization;
#[cfg(target_os = "macos")]
pub mod paths;
pub mod provider_composition;
pub mod agy;
pub mod basic;
pub mod catalog;
pub mod claude;
pub mod claude_desktop;
pub mod codex_catalog;
pub mod create;
pub mod delete;
pub mod dsh;
pub mod duplicate;
pub mod editor_merge;
pub mod endpoints;
pub mod gemini;
pub mod grok;
pub mod hermes;
pub mod icons;
pub mod import;
pub mod kimi;
pub mod mcode;
pub mod omp;
pub mod openclaw;
pub mod opencode;
pub mod operations;
pub mod path_routes;
pub mod pi;
pub mod presentation;
pub mod preview;
pub mod request_options;
pub mod snippets;
pub mod universal;
pub mod universal_sync;
pub mod update;
pub fn error(message: &str) -> Response {
    let (status, safe) = match message {
        "application provider is referenced" => {
            (StatusCode::CONFLICT, "Application provider is still referenced")
        }
        "application provider references unavailable" => {
            (StatusCode::CONFLICT, "Application provider references cannot be verified")
        }
        "application provider changed during update" => {
            (StatusCode::CONFLICT, "Application provider changed during update; retry")
        }
        "application provider already exists" => {
            (StatusCode::CONFLICT, "Application provider already exists")
        }
        "custom icon not found" => (StatusCode::NOT_FOUND, "Custom icon not found"),
        "application provider not found" => {
            (StatusCode::NOT_FOUND, "Application provider not found")
        }
        "application provider storage unavailable"
        | "invalid stored application provider profile" => {
            (StatusCode::SERVICE_UNAVAILABLE, "Application provider storage unavailable")
        }
        _ => (
            StatusCode::BAD_REQUEST,
            "Invalid application provider input or unsupported projection",
        ),
    };
    (status, Json(serde_json::json!({"message":safe}))).into_response()
}
pub fn store(database: Option<Extension<GlobalDatabase>>) -> Result<AppProviderStore, String> {
    let database = match database {
        Some(Extension(database)) => database,
        None => GlobalDatabase::for_home(&agent_paths::paths().home)
            .map_err(|_| "application provider storage unavailable")?,
    };
    AppProviderStore::new(database)
}

// Provider mutations have no query parameters. Reject unsupported constraints
// so a caller cannot turn an intended scoped write into an unscoped one.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderWriteQuery {}

/// Provider-record GET, PUT and POST routes. Compose PATCH and specialized routes separately.
pub fn router() -> Router {
    Router::new().route("/app-providers/{app}/{id}",
        get(read).put(save).post(create::create)
            .layer(DefaultBodyLimit::max(16 * 1024)))
}

pub async fn read(
    Extension(tenant): Extension<TenantScope>,
    database: Option<Extension<GlobalDatabase>>,
    Path((app, id)): Path<(AppId, String)>,
) -> Response {
    match tokio::task::spawn_blocking(move || store(database)?.get_summary(&tenant, app, &id)).await
    {
        Ok(Ok(summary)) => Json(summary).into_response(),
        Ok(Err(message)) => error(&message),
        Err(_) => error("application provider storage unavailable"),
    }
}
#[allow(clippy::too_many_arguments)]
pub async fn save(
    Extension(tenant): Extension<TenantScope>,
    database: Option<Extension<GlobalDatabase>>,
    Path((app, id)): Path<(AppId, String)>,
    policy: Option<Extension<claude::Policy>>,
    headers: axum::http::HeaderMap,
    _: axum::extract::Query<crate::ProviderWriteQuery>,
    body: Result<
        Json<vw_api_app_provider_base::claude::ClaudeOr<AppProviderWrite>>,
        JsonRejection,
    >,
) -> Response {
    let Ok(Json(profile)) = body else {
        return error("invalid input");
    };
    let profile = match profile {
        vw_api_app_provider_base::claude::ClaudeOr::Claude(request) => {
            if app != AppId::Claude {
                return StatusCode::BAD_REQUEST.into_response();
            }
            return claude::write(
                tenant,
                database,
                headers,
                policy,
                id,
                request,
                claude::WriteKind::Save,
            )
            .await;
        }
        vw_api_app_provider_base::claude::ClaudeOr::Legacy(profile) => profile,
    };
    match tokio::task::spawn_blocking(move || store(database)?.save(&tenant, app, &id, &profile))
        .await
    {
        Ok(Ok(summary)) => Json(summary).into_response(),
        Ok(Err(message)) => error(&message),
        Err(_) => error("application provider storage unavailable"),
    }
}

#[cfg(test)]
mod host_migration_6_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod host_migration_14_tests;

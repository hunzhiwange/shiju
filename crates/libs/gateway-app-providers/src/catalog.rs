//! Tenant catalog and independently authorized host configuration metadata.
use super::{AppProviderStore, error, store};

mod models_dev;
use agent_database::GlobalDatabase;
use axum::{
    Extension, Json, Router,
    extract::{Path, Query},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use std::path::PathBuf;
use {
    vw_api_app_identity::AppId,
    vw_api_transport::id::TenantScope,
};
#[derive(Clone)]
struct PolicyFile(Option<PathBuf>);
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Target {
    target_host_id: String,
}
pub fn router() -> Router {
    router_with_policy(std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(PathBuf::from))
}
pub fn router_with_policy(path: Option<PathBuf>) -> Router {
    Router::new()
        .route("/app-providers/{app}", get(list))
        .route("/app-providers/{app}/catalog/state", get(read))
        .route("/app-providers/{app}/catalog/models-dev", get(models_dev::list))
        .layer(Extension(PolicyFile(path)))
}
async fn list(
    Extension(tenant): Extension<TenantScope>,
    database: Option<Extension<GlobalDatabase>>,
    Path(app): Path<AppId>,
) -> Response {
    match tokio::task::spawn_blocking(move || {
        store_with_official_preset(database, &tenant, app)?.list(&tenant, app)
    })
    .await
    {
        Ok(Ok(rows)) => Json(rows).into_response(),
        Ok(Err(message)) => error(&message),
        Err(_) => error("application provider storage unavailable"),
    }
}
async fn read(
    Extension(policy): Extension<PolicyFile>,
    Extension(tenant): Extension<TenantScope>,
    database: Option<Extension<GlobalDatabase>>,
    headers: HeaderMap,
    Path(app): Path<AppId>,
    Query(target): Query<Target>,
) -> Result<Response, StatusCode> {
    tokio::task::spawn_blocking(move || {
        // Authorize before opening storage or configuration. No fallback to the client home.
        let home = crate::authorization::provider_config_home(
            policy.0.as_deref(),
            &headers,
            &tenant,
            &target.target_host_id,
        )?;
        let catalog = store_with_official_preset(database, &tenant, app).and_then(|store| {
            let rows = store.list(&tenant, app)?;
            let catalog = vw_agent_apps::providers::catalog::read(&home, app, rows);
            #[cfg(target_os = "macos")]
            let catalog = if app == AppId::Codex
                && headers
                    .get(vw_api_app_provider_edit::catalog::ISOLATED_LAUNCH_CATALOG_HEADER)
                    .is_some_and(|value| value == "true")
            {
                let mut catalog = catalog;
                for row in &mut catalog.rows {
                    row.isolated_launch_only = store
                        .codex_record(&tenant, &row.provider.id)?
                        .as_ref()
                        .is_some_and(app_provider_services::has_codex_binding);
                }
                catalog
            } else {
                catalog
            };
            Ok(catalog)
        });
        match catalog {
            Ok(catalog) => Ok(Json(catalog).into_response()),
            Err(message) => Ok(error(&message)),
        }
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
}

fn store_with_official_preset(
    database: Option<Extension<GlobalDatabase>>,
    tenant: &TenantScope,
    app: AppId,
) -> Result<AppProviderStore, String> {
    let store = store(database)?;
    store.ensure_official_preset(tenant, app)?;
    Ok(store)
}

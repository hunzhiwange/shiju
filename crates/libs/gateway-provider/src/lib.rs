//! Provider routes and connection contracts.
#![cfg(not(target_arch = "wasm32"))]

use std::{collections::HashMap, future::Future, pin::Pin};

use agent_provider as provider;
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, Query, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use gateway_types::ApiError;
use serde::{Deserialize, Serialize};
use vw_api_transport::id::TenantScope;

mod connection_routes;
mod connection_store;

pub use connection_routes::{
    API_KEY_METHOD_ID, ConnectionAction, ConnectionContext, ConnectionHost, ConnectionReply,
    ScopedConnectionRequest,
};
pub use connection_store::{
    ApiKeyTarget, AzureCliBinding, ConnectionCredential, ConnectionOwner, ConnectionStore, SelectedConnection,
    VertexAdcBinding,
};
pub use provider::provider::CatalogError as SettingsProviderError;

pub type HostFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

#[derive(Debug, Deserialize)]
pub struct InstanceQuery {
    pub directory: Option<String>,
    #[serde(default)]
    pub refresh: bool,
}

/// Binds the existing tenant and project instance contexts without spawning work.
pub type SettingsProviderList =
    (HashMap<String, provider::provider::Info>, HashMap<String, String>);

pub trait ProviderHost: Send + Sync + 'static {
    fn settings_provider_list(
        refresh: bool,
    ) -> HostFuture<Result<SettingsProviderList, SettingsProviderError>>;
    fn resolve_directory(query: &InstanceQuery, headers: &HeaderMap) -> String;
    fn with_context<T: Send + 'static>(
        tenant: TenantScope,
        directory: String,
        action: impl FnOnce() -> HostFuture<Result<T, ApiError>> + Send + 'static,
    ) -> HostFuture<Result<T, ApiError>>;
}

pub fn router<S, H: ConnectionHost>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .merge(connection_routes::router::<S, H>())
        .route("/provider", get(provider_list::<H>))
        .route("/provider/{provider_id}/oauth/authorize", post(provider_oauth_authorize))
        .route("/provider/{provider_id}/oauth/callback", post(provider_oauth_callback))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(axum::middleware::from_fn(connection_routes::no_store))
}

#[derive(Debug, Serialize)]
pub struct ProviderListResponse {
    pub all: Vec<provider::provider::Info>,
    pub default: HashMap<String, String>,
    pub connected: Vec<String>,
}

pub async fn provider_list<H: ConnectionHost>(
    Extension(tenant): Extension<TenantScope>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    database: Option<Extension<agent_database::GlobalDatabase>>,
) -> Result<Json<ProviderListResponse>, ApiError> {
    let directory = H::resolve_directory(&query, &headers);
    let ConnectionReply::List(connections) = H::connection_request(
        ConnectionContext {
            tenant: tenant.clone(),
            directory: directory.clone(),
            headers,
            database: database.map(|Extension(db)| db),
            browser_on_gateway_host: false,
        },
        ConnectionAction::List,
    )
    .await?
    else {
        return Err(ApiError::internal("invalid provider connection response"));
    };
    let mut connected = connections
        .into_iter()
        .filter(|connection| connection.inference_available != Some(false))
        .map(|connection| connection.provider_id)
        .collect::<Vec<_>>();
    connected.sort_unstable();
    connected.dedup();

    H::with_context(tenant, directory, move || {
        Box::pin(async move {
            let (providers, mut defaults) = H::settings_provider_list(query.refresh)
                .await
                .map_err(|_| ApiError::internal("model provider catalog unavailable"))?;
            let mut all = Vec::with_capacity(providers.len());
            for mut provider in providers.into_values() {
                if !defaults.contains_key(&provider.id) {
                    let models = provider::provider::sort(
                        provider
                            .models
                            .values()
                            .filter(|model| {
                                model.status == "active"
                                    || (!connected.contains(&provider.id)
                                        && !matches!(
                                            model.status.as_str(),
                                            "authorized" | "unavailable"
                                        ))
                            })
                            .cloned()
                            .collect(),
                    );
                    if let Some(model) = models.first() {
                        defaults.insert(provider.id.clone(), model.id.clone());
                    }
                }
                redact_provider(&mut provider);
                all.push(provider);
            }
            Ok(Json(ProviderListResponse { all, default: defaults, connected }))
        })
    })
    .await
}

/// Remove private transport options from provider catalog responses.
pub fn redact_provider(provider: &mut provider::provider::Info) {
    // The compatibility fields remain present for deserialization by older clients.
    provider.key = None;
    provider.options.clear();
    for model in provider.models.values_mut() {
        // Arbitrary transport options and custom headers may carry credentials.
        model.options.clear();
        model.headers.clear();
        model.variants.retain(|name, values| {
            values.len() == 1
                && matches!(
                    (
                        name.as_str(),
                        values.get("service_tier").and_then(serde_json::Value::as_str)
                    ),
                    ("fast", Some("priority")) | ("ultrafast", Some("ultrafast"))
                )
        });
        redact_url(&mut model.api.url);
        if let Some(protocols) = &mut model.api.protocols {
            protocols.retain_mut(|protocol| {
                redact_url(&mut protocol.url);
                !protocol.url.is_empty()
            });
        }
    }
}

fn redact_url(value: &mut String) {
    match url::Url::parse(value) {
        Ok(mut url) if matches!(url.scheme(), "http" | "https") => {
            let _ = url.set_username("");
            let _ = url.set_password(None);
            url.set_query(None);
            url.set_fragment(None);
            *value = url.to_string();
        }
        _ => value.clear(),
    }
}

#[derive(Debug, Deserialize)]
pub struct OAuthAuthorizeRequest {
    pub method: usize,
}

#[derive(Deserialize)]
pub struct OAuthCallbackRequest {
    pub method: usize,
    pub code: Option<String>,
}

pub async fn provider_oauth_authorize(
    Path(_provider_id): Path<String>,
    body: Result<Json<OAuthAuthorizeRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    validate_legacy_body(body)?;
    Err(ApiError::not_implemented(
        "numeric OAuth methods are unsupported; use provider connection methods",
    ))
}

pub async fn provider_oauth_callback(
    Path(_provider_id): Path<String>,
    body: Result<Json<OAuthCallbackRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    validate_legacy_body(body)?;
    Err(ApiError::not_implemented(
        "numeric OAuth methods are unsupported; use provider connection methods",
    ))
}

fn validate_legacy_body<T>(body: Result<Json<T>, JsonRejection>) -> Result<(), ApiError> {
    body.map(|_| ()).map_err(|error| ApiError {
        status: error.status(),
        message: "invalid OAuth request".into(),
    })
}

#[cfg(test)]
mod host_migration_16_tests;

#[cfg(test)]
mod model_connections_tests;

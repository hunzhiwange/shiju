//! Provider routes and connection contracts.
#![cfg(not(target_arch = "wasm32"))]

use std::{collections::HashMap, future::Future, net::SocketAddr, pin::Pin};

use agent_provider as provider;
use axum::{
    Extension, Json, Router,
    extract::{ConnectInfo, DefaultBodyLimit, Query},
    http::{HeaderMap, Uri, header, uri::Authority},
    routing::get,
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
    ApiKeyTarget, AzureCliBinding, CHATGPT_METHOD_ID, ConnectionCredential, ConnectionOwner,
    ConnectionStore, MANAGED_ACCOUNT_METHOD_ID, SelectedConnection, VertexAdcBinding,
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
    (HashMap<String, provider::provider::Info>, HashMap<String, String>, Option<String>);

/// Installed only on a loopback listener with tunneling disabled.
#[derive(Clone, Copy)]
pub struct LocalProviderCatalog;

pub trait ProviderHost: Send + Sync + 'static {
    fn settings_provider_list(
        refresh: bool,
        allow_local_credentials: bool,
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
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(axum::middleware::from_fn(connection_routes::no_store))
}

#[derive(Debug, Serialize)]
pub struct ProviderListResponse {
    pub all: Vec<provider::provider::Info>,
    pub default: HashMap<String, String>,
    pub default_model: Option<String>,
    pub connected: Vec<String>,
}

pub async fn provider_list<H: ConnectionHost>(
    Extension(tenant): Extension<TenantScope>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    database: Option<Extension<agent_database::GlobalDatabase>>,
    local: Option<Extension<LocalProviderCatalog>>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    uri: Uri,
) -> Result<Json<ProviderListResponse>, ApiError> {
    let directory = H::resolve_directory(&query, &headers);
    let allow_local_credentials = is_local_catalog_request(&tenant, local, peer, &uri, &headers);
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
    let selected_openai_subscription = connections.iter().any(|connection| {
        connection.provider_id == "openai"
            && connection.selected
            && connection.inference_available == Some(true)
            && matches!(
                connection.method_id.as_str(),
                CHATGPT_METHOD_ID | MANAGED_ACCOUNT_METHOD_ID
            )
    });
    let mut connected = connections
        .into_iter()
        .filter(|connection| connection.inference_available != Some(false))
        .map(|connection| connection.provider_id)
        .collect::<Vec<_>>();
    H::with_context(tenant, directory, move || {
        Box::pin(async move {
            let (mut providers, mut defaults, default_model) =
                H::settings_provider_list(query.refresh, allow_local_credentials)
                    .await
                    .map_err(|_| ApiError::internal("model provider catalog unavailable"))?;
            if selected_openai_subscription {
                use provider::provider::{Info, ProviderSource};
                providers.entry("openai".into()).or_insert_with(|| Info {
                    id: "openai".into(),
                    name: "OpenAI".into(),
                    source: ProviderSource::Api,
                    env: Vec::new(),
                    key: None,
                    options: HashMap::new(),
                    models: HashMap::new(),
                }).source = ProviderSource::Api;
            }
            if allow_local_credentials {
                connected.extend(providers.values().filter_map(|provider| {
                    provider.key.as_deref().filter(|key| !key.trim().is_empty())
                        .map(|_| provider.id.clone())
                }));
            }
            connected.sort_unstable();
            connected.dedup();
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
            Ok(Json(ProviderListResponse { all, default: defaults, default_model, connected }))
        })
    })
    .await
}

/// Match the direct local connection permitted to inspect a provider's model catalog.
pub fn is_local_catalog_request(
    tenant: &TenantScope,
    local: Option<Extension<LocalProviderCatalog>>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    uri: &Uri,
    headers: &HeaderMap,
) -> bool {
    local.is_some()
        && tenant == &TenantScope::default()
        && peer.is_some_and(|Extension(ConnectInfo(peer))| peer.ip().is_loopback())
        && loopback_authority(uri, headers)
        && !headers.keys().any(|key| {
            key == header::FORWARDED || key.as_str().starts_with("x-forwarded-")
        })
}

fn loopback_authority(uri: &Uri, headers: &HeaderMap) -> bool {
    let authority = uri.authority().cloned().or_else(|| {
        headers.get(header::HOST).and_then(|value| value.to_str().ok()?.parse::<Authority>().ok())
    });
    authority.is_some_and(|authority| {
        let host = authority.host().trim_matches(['[', ']']);
        host.eq_ignore_ascii_case("localhost")
            || host.parse::<std::net::IpAddr>().is_ok_and(|address| address.is_loopback())
    })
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

#[cfg(test)]
mod host_migration_16_tests;

#[cfg(test)]
mod model_connections_tests;

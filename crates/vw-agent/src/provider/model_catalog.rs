//! Host lifecycle and tenant-owned storage port for the provider catalog.
use crate::config::{Config, Error};
pub use agent_provider::model_catalog::*;

#[cfg(not(target_arch = "wasm32"))]
mod connections {
    use super::*;
    use crate::provider::connections::environment_key;
    use agent_provider::provider::{ApiInfo, from_models_dev_provider, normalize_adapter};
    use gateway_provider::{
        ConnectionCredential, ConnectionOwner, ConnectionStore, SelectedConnection,
    };
    use std::{collections::BTreeMap, sync::LazyLock, time::Duration};
    use vw_api_transport::{LOCAL_HOST_ID, TenantScope};

    const GRANT_TTL: Duration = Duration::from_secs(300);
    const RETRY_DELAY: Duration = Duration::from_secs(15);
    static CACHE: LazyLock<ConnectionCatalogCache> = LazyLock::new(ConnectionCatalogCache::default);

    pub(super) async fn read(
        config: Config,
        mut discover: bool,
        mut refresh: bool,
    ) -> Result<ConnectionCatalogs, Error> {
        let tenant = crate::session::ui_store::current_tenant_scope();
        let directory = agent_project::instance::directory();
        let mut selections = read_selections(&tenant, &directory).await?;
        loop {
            let mut catalogs = BTreeMap::new();
            let tasks = selections.iter().map(|(id, selection)| {
                let tenant = &tenant;
                let directory = &directory;
                let config = &config;
                async move {
                    let catalog = match selection {
                        None => ConnectionCatalog::Unavailable,
                        Some(selection) => {
                            selected_catalog(
                                tenant, directory, config, selection, discover, refresh,
                            )
                            .await?
                        }
                    };
                    Ok::<_, Error>((id.clone(), catalog))
                }
            });
            for result in futures_util::future::join_all(tasks).await {
                let (id, catalog) = result?;
                catalogs.insert(id, catalog);
            }
            if !discover || selections.is_empty() {
                return Ok(catalogs);
            }
            // Account discovery runs outside the resolver's lock. Re-read the store so a
            // late response cannot make an old connection visible to the caller.
            let current = read_selections(&tenant, &directory).await?;
            if current == selections {
                return Ok(catalogs);
            }
            for (id, selection) in &selections {
                if current.get(id) != Some(selection)
                    && let Some(selection) = selection
                {
                    CACHE.invalidate(&key(tenant.clone(), &directory, selection));
                }
            }
            selections = current;
            // The new selection must be probed with the resolver's freshly read configuration.
            discover = false;
            refresh = false;
        }
    }

    async fn read_selections(
        tenant: &TenantScope,
        directory: &str,
    ) -> Result<BTreeMap<String, Option<SelectedConnection>>, Error> {
        let tenant = tenant.clone();
        let directory = directory.to_owned();
        crate::global_database::run_isolated(move || {
            open_store()?
                .catalog_connections(&ConnectionOwner {
                    tenant: &tenant,
                    host: LOCAL_HOST_ID,
                    directory: &directory,
                })
                .map_err(|_| unavailable())
        })
        .await
        .map_err(|_| unavailable())?
    }

    fn open_store() -> Result<ConnectionStore, Error> {
        let home = &agent_paths::paths().home;
        let database =
            crate::global_database::GlobalDatabase::for_home(home).map_err(|_| unavailable())?;
        ConnectionStore::new(database, &config_runtime_paths::home_config_dir(home))
            .map_err(|_| unavailable())
    }

    fn key(
        scope: TenantScope,
        directory: &str,
        selection: &SelectedConnection,
    ) -> ConnectionCatalogKey {
        ConnectionCatalogKey {
            scope,
            host: LOCAL_HOST_ID.into(),
            directory: directory.into(),
            provider_id: selection.summary.provider_id.clone(),
            connection_id: selection.summary.connection_id.clone(),
            method_id: selection.summary.method_id.clone(),
            binding_revision: selection.revision.clone(),
            endpoint_revision: None,
        }
    }

    async fn selected_catalog(
        tenant: &TenantScope,
        directory: &str,
        config: &Config,
        selection: &SelectedConnection,
        discover: bool,
        refresh: bool,
    ) -> Result<ConnectionCatalog, Error> {
        let mut key = key(tenant.clone(), directory, selection);
        if key.provider_id == "openai"
            && key.method_id == super::super::connections::MANAGED_ACCOUNT_METHOD_ID
            && matches!(selection.credential, ConnectionCredential::Managed { .. })
        {
            return managed_codex_catalog(key, discover, refresh).await;
        }
        let api_key = match &selection.credential {
            ConnectionCredential::Environment if key.method_id == environment_key::METHOD_ID => {
                let owner = ConnectionOwner { tenant, host: LOCAL_HOST_ID, directory };
                let Ok((revision, endpoint, bearer)) = environment_key::catalog(&owner, selection)
                else {
                    return Ok(ConnectionCatalog::Unavailable);
                };
                key.binding_revision = revision;
                Some((endpoint, Some(bearer)))
            }
            ConnectionCredential::ApiKey { .. }
                if key.method_id == gateway_provider::API_KEY_METHOD_ID =>
            {
                api_key_endpoint(config, &key.provider_id).await.map(|endpoint| (endpoint, None))
            }
            _ => None,
        };
        if let Some((endpoint, environment_key)) = api_key {
            // A credential selected for one endpoint must not make a previous endpoint
            // or its model list reusable after a provider configuration change.
            key.endpoint_revision = Some((endpoint.url.clone(), endpoint.adapter.clone()));
            let cached = CACHE.read(&key);
            if discover
                && (refresh
                    || cached
                        .as_ref()
                        .is_none_or(|snapshot| !snapshot.is_fresh(GRANT_TTL, RETRY_DELAY)))
                && let Some(ticket) = CACHE.begin(key.clone())
            {
                let bearer = if let Some(bearer) = environment_key {
                    bearer
                } else if let ConnectionCredential::ApiKey { encrypted } = &selection.credential {
                    let encrypted = encrypted.clone();
                    crate::global_database::run_isolated(move || {
                        open_store()?.open_api_key(&encrypted).map_err(|_| unavailable())
                    })
                    .await
                    .map_err(|_| unavailable())??
                } else {
                    return Err(unavailable());
                };
                let result = provider_model_discovery::discover_openai_compatible_models(
                    &endpoint.url,
                    Some(&bearer),
                )
                .await;
                ticket.finish(result.ok().map(|ids| AuthorizedModels {
                    model_ids: ids.into_iter().collect(),
                    endpoint: Some(endpoint),
                }));
            }
        }
        let snapshot = CACHE
            .read(&key)
            .filter(|snapshot| snapshot.is_pending() || snapshot.is_fresh(GRANT_TTL, RETRY_DELAY))
            .unwrap_or_default();
        Ok(ConnectionCatalog::Selected { key, snapshot, public_metadata: None, profile: None })
    }

    async fn managed_codex_catalog(
        key: ConnectionCatalogKey,
        discover: bool,
        refresh: bool,
    ) -> Result<ConnectionCatalog, Error> {
        let scope = key.scope.clone();
        let directory = key.directory.clone();
        let connection_id = key.connection_id.clone();
        let authorized = crate::global_database::run_isolated(move || {
            super::super::connections::authorize_catalog_account(scope, directory, &connection_id)
        })
        .await
        .map_err(|_| unavailable())?;
        if authorized.is_err() {
            return Ok(ConnectionCatalog::Unavailable);
        }
        let profile = SubscriptionProfile::Codex;
        let metadata = if discover {
            provider_model_cache::subscription_snapshot(profile, refresh).await
        } else {
            provider_model_cache::cached_subscription_snapshot(profile).await
        };
        let snapshot = metadata
            .providers
            .get(profile.provider_id())
            .map(|provider| {
                ConnectionCatalogSnapshot::static_models(AuthorizedModels {
                    model_ids: provider.models.keys().cloned().collect(),
                    endpoint: Some(ApiInfo {
                        id: String::new(),
                        url: "https://chatgpt.com/backend-api/codex".into(),
                        adapter: "openai-responses".into(),
                        protocols: None,
                    }),
                })
            })
            .unwrap_or_default();
        Ok(ConnectionCatalog::Selected {
            key,
            snapshot,
            public_metadata: Some(metadata),
            profile: Some(profile),
        })
    }

    async fn api_key_endpoint(config: &Config, provider_id: &str) -> Option<ApiInfo> {
        let baseline = provider_model_cache::snapshot().await;
        let configured = config.providers.get(provider_id).filter(|value| value.is_object());
        let provider = baseline.providers.get(provider_id).cloned().map(from_models_dev_provider);
        let configured_api = configured.and_then(|value| value["api"].as_str());
        let configured_adapter = configured.and_then(|value| value["adapter"].as_str());
        if configured_api.is_none()
            && provider.as_ref().is_some_and(|provider| {
                provider.models.values().any(|model| !is_compatible(&model.api.adapter))
            })
        {
            return None;
        }
        let adapter = configured_adapter
            .map(normalize_adapter)
            .or_else(|| {
                let mut adapters =
                    provider.as_ref()?.models.values().map(|model| model.api.adapter.as_str());
                let first = adapters.next()?;
                adapters.all(|adapter| adapter == first).then(|| first.to_owned())
            })
            .unwrap_or_else(agent_provider::provider::default_adapter);
        if !is_compatible(&adapter) {
            return None;
        }
        let base = if let Some(url) = configured_api {
            url.trim().trim_end_matches('/').to_owned()
        } else {
            provider_model_discovery::resolve_api_base(&provider?, None)?
        };
        let url = reqwest::Url::parse(&base).ok()?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return None;
        }
        Some(ApiInfo { id: String::new(), url: base, adapter, protocols: None })
    }

    fn is_compatible(adapter: &str) -> bool {
        matches!(adapter, "openai-compatible" | "openai-responses")
    }

    fn unavailable() -> Error {
        Error::Invalid("model connection catalog unavailable".into())
    }
}

pub(crate) async fn read_connections(
    config: Config,
    discover: bool,
    refresh: bool,
) -> Result<ConnectionCatalogs, Error> {
    #[cfg(not(target_arch = "wasm32"))]
    return connections::read(config, discover, refresh).await;
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (config, discover, refresh);
        Ok(ConnectionCatalogs::new())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn read(config: &Config) -> Result<DeploymentCatalogs, Error> {
    let config = config.clone();
    let tenant = crate::session::ui_store::current_tenant_scope();
    crate::global_database::run_isolated(move || {
        // Open storage lazily: unbound configurations must not require a database.
        let mut database = None;
        read_with(&config, |deployment| {
            if database.is_none() {
                database = Some(
                    crate::global_database::GlobalDatabase::for_home(&crate::global::paths().home)
                        .map_err(|_| {
                            Error::Invalid("application provider storage unavailable".into())
                        })?,
                );
            }
            let record = crate::app_providers::AppProviderStore::preview_record(
                database.as_ref().expect("opened catalog storage"),
                &tenant,
                deployment.app_id,
                &deployment.provider_id,
            )
            .map_err(Error::Invalid)?;
            vw_agent_apps::models::edits::read(&tenant, deployment, &record).map_err(Error::Invalid)
        })
    })
    .await
    .map_err(|_| Error::Invalid("application provider storage unavailable".into()))?
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn read(_: &Config) -> Result<DeploymentCatalogs, Error> {
    Ok(std::collections::BTreeMap::new())
}

use crate::config::{Config, Error};
pub use agent_provider::model_catalog::*;

#[cfg(not(target_arch = "wasm32"))]
mod connections {
    use super::*;
    use crate::provider::connections::alibaba_coding;
    use crate::provider::connections::alibaba_token;
    use crate::provider::connections::azure_key;
    use crate::provider::connections::bedrock_key;
    use crate::provider::connections::kuae_coding;
    #[cfg(target_os = "macos")]
    use crate::provider::connections::managed_codex;
    use crate::provider::connections::minimax_token;
    use crate::provider::connections::opencode_console_key;
    use crate::provider::connections::scnet_token;
    use crate::provider::connections::snowflake_oauth;
    use crate::provider::connections::snowflake_pat;
    use crate::provider::connections::tencent_coding;
    use crate::provider::connections::tencent_token;
    use crate::provider::connections::vertex_express_key;
    use crate::provider::connections::volcengine_coding;
    use crate::provider::connections::{
        GLM_CODING_PLAN_PROVIDERS, MANAGED_ACCOUNT_METHOD_ID, RETIRED_UMANS_CODING_PLAN,
        is_registered_method,
    };
    use crate::provider::connections::{bedrock_profile, vertex_adc};
    use crate::provider::connections::{
        chatgpt, environment_key, gitlab_oauth, manual_key, poe_oauth,
    };
    use crate::provider::connections::{digitalocean_oauth, kimi_code};
    use crate::provider::connections::{openrouter_key, stepfun_plan};
    use agent_provider::provider::ApiInfo;
    use gateway_provider::{
        ConnectionCredential, ConnectionOwner, ConnectionStore, SelectedConnection,
    };
    use model_transport::xiaomi_token;
    use std::{collections::BTreeMap, sync::LazyLock, time::Duration};
    use vw_api_transport::{LOCAL_HOST_ID, TenantScope};

    const GRANT_TTL: Duration = Duration::from_secs(300);
    const RETRY_DELAY: Duration = Duration::from_secs(15);
    static CACHE: LazyLock<ConnectionCatalogCache> = LazyLock::new(ConnectionCatalogCache::default);

    #[cfg(test)]
    tokio::task_local! {
        pub(super) static RENEWAL_BEFORE_SEND: std::sync::Arc<(tokio::sync::Notify, tokio::sync::Notify)>;
    }

    #[cfg(test)]
    pub(super) async fn expire_grant(model: &agent_provider::provider::Model) {
        let tenant = crate::session::ui_store::current_tenant_scope();
        let directory = agent_project::instance::directory();
        let selections = read_selections(&tenant, &directory).await.unwrap();
        let selection = selections[&model.provider_id].as_ref().unwrap();
        let mut key = key(tenant, &directory, selection);
        if key.method_id == gateway_provider::API_KEY_METHOD_ID {
            key.endpoint_revision = Some((model.api.url.clone(), model.api.adapter.clone()));
        }
        CACHE.age_grant_for_test(&key, GRANT_TTL);
    }

    pub(super) async fn read(
        config: Config,
        mut discover: bool,
        mut refresh: bool,
    ) -> Result<ConnectionCatalogs, Error> {
        let tenant = crate::session::ui_store::current_tenant_scope();
        let directory = agent_project::instance::directory();
        let mut selections = read_selections(&tenant, &directory).await?;
        loop {
            let mut catalogs: ConnectionCatalogs = GLM_CODING_PLAN_PROVIDERS
                .into_iter()
                .chain([RETIRED_UMANS_CODING_PLAN])
                .map(|id| (id.into(), ConnectionCatalog::Unavailable))
                .collect();
            let eligible = selections.iter().filter(|(id, _)| !catalogs.contains_key(*id));
            let tasks = eligible.map(|(id, selection)| {
                let tenant = &tenant;
                let directory = &directory;
                let config = &config;
                async move {
                    let catalog = match selection {
                        None => ConnectionCatalog::Unavailable,
                        Some(selection) => {
                            selected_catalog(
                                tenant, directory, config, selection, discover, refresh, None,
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
            catalogs
                .entry(super::super::connections::opencode_go::PROVIDER.into())
                .or_insert(ConnectionCatalog::Unavailable);
            catalogs
                .entry(volcengine_coding::PROVIDER.into())
                .or_insert(ConnectionCatalog::Unavailable);
            catalogs
                .entry(vertex_express_key::PROVIDER.into())
                .or_insert(ConnectionCatalog::Unavailable);
            catalogs.entry(azure_key::PROVIDER.into()).or_insert(ConnectionCatalog::Unavailable);
            catalogs
                .entry(snowflake_pat::PROVIDER.into())
                .or_insert(ConnectionCatalog::Unavailable);
            catalogs.entry(kuae_coding::PROVIDER.into()).or_insert(ConnectionCatalog::Unavailable);
            catalogs.entry(bedrock_key::PROVIDER.into()).or_insert(ConnectionCatalog::Unavailable);
            for provider in vertex_adc::PROVIDERS {
                catalogs.entry((*provider).into()).or_insert(ConnectionCatalog::Unavailable);
            }
            for provider in minimax_token::PROVIDERS {
                catalogs.entry(provider.into()).or_insert(ConnectionCatalog::Unavailable);
            }
            for region in xiaomi_token::REGIONS {
                catalogs.entry(region.provider.into()).or_insert(ConnectionCatalog::Unavailable);
            }
            for provider in stepfun_plan::PROVIDERS {
                catalogs.entry(provider.into()).or_insert(ConnectionCatalog::Unavailable);
            }
            for provider in alibaba_token::PROVIDERS {
                catalogs.entry(provider.into()).or_insert(ConnectionCatalog::Unavailable);
            }
            for provider in alibaba_coding::PROVIDERS {
                catalogs.entry(provider.into()).or_insert(ConnectionCatalog::Unavailable);
            }
            catalogs
                .entry(tencent_coding::PROVIDER.into())
                .or_insert(ConnectionCatalog::Unavailable);
            catalogs.entry(scnet_token::PROVIDER.into()).or_insert(ConnectionCatalog::Unavailable);
            for provider in tencent_token::PROVIDERS {
                catalogs.entry(provider.into()).or_insert(ConnectionCatalog::Unavailable);
            }
            if !discover || selections.is_empty() {
                return Ok(catalogs);
            }
            let current = read_selections(&tenant, &directory).await?;
            if current.len() == selections.len()
                && selections.iter().all(|(id, selected)| same_selection(current.get(id), selected))
            {
                return Ok(catalogs);
            }
            for (id, selection) in &selections {
                if !same_selection(current.get(id), selection)
                    && let Some(selection) = selection
                {
                    CACHE.invalidate(&key(tenant.clone(), &directory, selection));
                }
            }
            selections = current;
            discover = false;
            refresh = false;
        }
    }

    fn same_selection(
        current: Option<&Option<SelectedConnection>>,
        previous: &Option<SelectedConnection>,
    ) -> bool {
        if let (Some(Some(current)), Some(previous)) = (current, previous)
            && previous.summary.method_id == snowflake_oauth::METHOD_ID
        {
            return current.summary == previous.summary && current.revision == previous.revision;
        }
        match (current, previous) {
            (Some(Some(current)), Some(previous))
                if matches!(
                    previous.summary.method_id.as_str(),
                    gitlab_oauth::METHOD_ID | digitalocean_oauth::METHOD_ID
                ) =>
            {
                current.summary == previous.summary && current.revision == previous.revision
            }
            _ => current == Some(previous),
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

    pub(super) async fn renew(config: Config, expected: ConnectionCatalogKey) -> Result<(), Error> {
        let tenant = crate::session::ui_store::current_tenant_scope();
        let directory = agent_project::instance::directory();
        let openai_subscription = expected.provider_id == "openai"
            && matches!(
                expected.method_id.as_str(),
                chatgpt::METHOD_ID | MANAGED_ACCOUNT_METHOD_ID
            );
        if tenant != expected.scope
            || directory != expected.directory
            || (!openai_subscription && expected.method_id != gateway_provider::API_KEY_METHOD_ID)
            || GLM_CODING_PLAN_PROVIDERS.contains(&expected.provider_id.as_str())
            || expected.provider_id == RETIRED_UMANS_CODING_PLAN
        {
            return Ok(());
        }
        let selections = read_selections(&tenant, &directory).await?;
        let Some(Some(selection)) = selections.get(&expected.provider_id) else {
            return Ok(());
        };
        selected_catalog(&tenant, &directory, &config, selection, false, false, Some(&expected))
            .await?;
        Ok(())
    }

    async fn renew_manual_grant(
        key: ConnectionCatalogKey,
        selection: SelectedConnection,
        endpoint: ApiInfo,
        ticket: ConnectionDiscovery<'static>,
    ) -> Result<(), Error> {
        use std::{
            future::{Future, poll_fn},
            task::{Context, Poll},
        };

        #[cfg(test)]
        if let Ok(barrier) = RENEWAL_BEFORE_SEND.try_with(Clone::clone) {
            barrier.0.notify_one();
            barrier.1.notified().await;
        }
        let runtime = tokio::runtime::Handle::current();
        let waker = poll_fn(|cx| Poll::Ready(cx.waker().clone())).await;
        let cancel = tokio_util::sync::CancellationToken::new();
        let _cancel_on_drop = cancel.clone().drop_guard();
        let send_key = key.clone();
        let send_selection = selection.clone();
        let send_endpoint = endpoint.clone();
        let (request, first) = crate::global_database::run_isolated(move || {
            let store = open_store()?;
            let owner = ConnectionOwner {
                tenant: &send_key.scope,
                host: &send_key.host,
                directory: &send_key.directory,
            };
            store
                .with_current_selection(&owner, &send_selection, |credential| {
                    let ConnectionCredential::ApiKey { encrypted, target: Some(target) } =
                        credential
                    else {
                        return Err(gateway_types::ApiError::conflict("model connection changed"));
                    };
                    if cancel.is_cancelled()
                        || target.url != send_endpoint.url
                        || target.adapter != send_endpoint.adapter
                    {
                        return Err(gateway_types::ApiError::conflict(
                            "model connection unavailable",
                        ));
                    }
                    let bearer = store.open_api_key(encrypted)?;
                    if !provider_model_discovery::is_real_bearer(&bearer) {
                        return Err(gateway_types::ApiError::conflict(
                            "model connection unavailable",
                        ));
                    }
                    let mut request =
                        Box::pin(
                            async move { manual_key::discover(&send_endpoint, &bearer).await },
                        );
                    let _entered = runtime.enter();
                    let first = request.as_mut().poll(&mut Context::from_waker(&waker));
                    Ok((request, first))
                })
                .map_err(|_| unavailable())
        })
        .await
        .map_err(|_| unavailable())??;
        let models = match first {
            Poll::Ready(models) => models,
            Poll::Pending => request.await,
        };
        crate::global_database::run_isolated(move || {
            let owner =
                ConnectionOwner { tenant: &key.scope, host: &key.host, directory: &key.directory };
            open_store()?
                .with_current_selection(&owner, &selection, |_| {
                    ticket.finish(models.map(|ids| AuthorizedModels::with_endpoint(ids, endpoint)));
                    Ok(())
                })
                .map_err(|_| unavailable())
        })
        .await
        .map_err(|_| unavailable())?
    }

    fn key(
        scope: TenantScope,
        directory: &str,
        selection: &SelectedConnection,
    ) -> ConnectionCatalogKey {
        #[cfg(target_os = "macos")]
        let endpoint_revision = (selection.summary.provider_id == "openai"
            && selection.summary.method_id == MANAGED_ACCOUNT_METHOD_ID)
            .then(|| (managed_codex::API_BASE.into(), managed_codex::CLIENT_VERSION.into()));
        #[cfg(not(target_os = "macos"))]
        let endpoint_revision = None;
        ConnectionCatalogKey {
            scope,
            host: LOCAL_HOST_ID.into(),
            directory: directory.into(),
            provider_id: selection.summary.provider_id.clone(),
            connection_id: selection.summary.connection_id.clone(),
            method_id: selection.summary.method_id.clone(),
            binding_revision: selection.revision.clone(),
            endpoint_revision,
        }
    }

    async fn selected_catalog(
        tenant: &TenantScope,
        directory: &str,
        config: &Config,
        selection: &SelectedConnection,
        discover: bool,
        refresh: bool,
        renew: Option<&ConnectionCatalogKey>,
    ) -> Result<ConnectionCatalog, Error> {
        let mut key = key(tenant.clone(), directory, selection);
        if !is_registered_method(&key.method_id) {
            return Ok(ConnectionCatalog::Unavailable);
        }
        if key.method_id == bedrock_profile::METHOD_ID {
            let owner = ConnectionOwner { tenant, host: LOCAL_HOST_ID, directory };
            if !bedrock_profile::eligible(&owner, selection) {
                return Ok(ConnectionCatalog::Unavailable);
            }
            if discover
                && (refresh
                    || CACHE
                        .read(&key)
                        .is_none_or(|snapshot| !snapshot.is_fresh(GRANT_TTL, RETRY_DELAY)))
                && let Some(ticket) = CACHE.begin(key.clone())
            {
                ticket.finish(bedrock_profile::discover(&owner, selection).await.ok());
            }
            return Ok(api_key_catalog(key));
        }
        if !scnet_token::available(&key.provider_id, tenant) {
            return Ok(ConnectionCatalog::Unavailable);
        }
        if key.method_id == vertex_adc::METHOD_ID {
            let owner = ConnectionOwner { tenant, host: LOCAL_HOST_ID, directory };
            let Ok(account) = vertex_adc::Account::selected(&owner, selection) else {
                CACHE.invalidate(&key);
                return Ok(ConnectionCatalog::Unavailable);
            };
            if discover
                && (refresh
                    || CACHE
                        .read(&key)
                        .is_none_or(|snapshot| !snapshot.is_fresh(GRANT_TTL, RETRY_DELAY)))
                && let Some(ticket) = CACHE.begin(key.clone())
            {
                ticket.finish(account.catalog().await.ok());
            }
            return Ok(api_key_catalog(key));
        }
        if key.method_id == super::super::connections::azure_entra::METHOD_ID {
            let owner = ConnectionOwner { tenant, host: LOCAL_HOST_ID, directory };
            let Ok(cli) =
                super::super::connections::azure_entra::AzureCli::selected(&owner, selection)
            else {
                return Ok(ConnectionCatalog::Unavailable);
            };
            let cached = CACHE.read(&key);
            if (discover || cached.as_ref().is_some_and(|snapshot| snapshot.models.is_some()))
                && cli.verify_user().await.is_err()
            {
                CACHE.invalidate(&key);
                return Ok(api_key_catalog(key));
            }
            if discover
                && (refresh
                    || cached
                        .as_ref()
                        .is_none_or(|snapshot| !snapshot.is_fresh(GRANT_TTL, RETRY_DELAY)))
                && let Some(ticket) = CACHE.begin(key.clone())
            {
                ticket.finish(cli.catalog().await.ok());
            }
            return Ok(api_key_catalog(key));
        }
        if key.method_id == digitalocean_oauth::METHOD_ID {
            let account = digitalocean_oauth::Account::selected(tenant, directory, selection);
            let access = match account {
                Ok(account) => account.access_token().await,
                Err(error) => Err(error),
            };
            let Ok(access) = access else {
                CACHE.invalidate(&key);
                return Ok(ConnectionCatalog::Unavailable);
            };
            if discover
                && (refresh
                    || CACHE
                        .read(&key)
                        .is_none_or(|snapshot| !snapshot.is_fresh(GRANT_TTL, RETRY_DELAY)))
                && let Some(ticket) = CACHE.begin(key.clone())
            {
                ticket.finish(digitalocean_oauth::discover(&access).await.ok());
            }
            return Ok(api_key_catalog(key));
        }
        if key.method_id == snowflake_oauth::METHOD_ID {
            let Ok(account) = snowflake_oauth::Account::selected(tenant, directory, selection)
            else {
                return Ok(ConnectionCatalog::Unavailable);
            };
            let Ok(grant) = account.grant().await else {
                CACHE.invalidate(&key);
                return Ok(ConnectionCatalog::Unavailable);
            };
            if discover
                && (refresh
                    || CACHE
                        .read(&key)
                        .is_none_or(|snapshot| !snapshot.is_fresh(GRANT_TTL, RETRY_DELAY)))
                && let Some(ticket) = CACHE.begin(key.clone())
            {
                ticket.finish(grant.catalog().await.ok());
            }
            return Ok(api_key_catalog(key));
        }
        if gitlab_oauth::is_duo_method(&key.method_id) {
            return gitlab_catalog(key, discover, refresh).await;
        }
        if key.method_id == chatgpt::METHOD_ID {
            let renew = renew == Some(&key);
            return chatgpt_catalog(key, discover, refresh, renew).await;
        }
        if key.provider_id == "openai"
            && key.method_id == MANAGED_ACCOUNT_METHOD_ID
            && matches!(selection.credential, ConnectionCredential::Managed { .. })
        {
            #[cfg(target_os = "macos")]
            {
                let renew = renew == Some(&key);
                return managed_codex_catalog(key, discover, refresh, renew).await;
            }
            #[cfg(not(target_os = "macos"))]
            return Ok(ConnectionCatalog::Unavailable);
        }
        #[cfg(unix)]
        if key.provider_id == super::super::connections::copilot_device::PROVIDER
            && super::super::connections::copilot_device::is_method(&key.method_id)
        {
            return managed_copilot_catalog(key, selection.clone(), discover, refresh).await;
        }
        if key.method_id == snowflake_pat::METHOD_ID {
            let Ok((account, encrypted)) = snowflake_pat::binding(selection) else {
                return Ok(ConnectionCatalog::Unavailable);
            };
            if discover
                && (refresh
                    || CACHE
                        .read(&key)
                        .is_none_or(|snapshot| !snapshot.is_fresh(GRANT_TTL, RETRY_DELAY)))
                && let Some(ticket) = CACHE.begin(key.clone())
            {
                let encrypted = encrypted.to_owned();
                let bearer = crate::global_database::run_isolated(move || {
                    open_store()?.open_api_key(&encrypted).map_err(|_| unavailable())
                })
                .await
                .map_err(|_| unavailable())??;
                ticket.finish(snowflake_pat::discover(&account, &bearer).await.ok());
            }
            return Ok(api_key_catalog(key));
        }
        if key.method_id == opencode_console_key::METHOD_ID {
            let ConnectionCredential::ApiKey { encrypted, target: Some(target) } =
                &selection.credential
            else {
                return Ok(ConnectionCatalog::Unavailable);
            };
            if !opencode_console_key::matches_target(&key.provider_id, target) {
                return Ok(ConnectionCatalog::Unavailable);
            }
            if discover
                && (refresh
                    || CACHE
                        .read(&key)
                        .is_none_or(|snapshot| !snapshot.is_fresh(GRANT_TTL, RETRY_DELAY)))
                && let Some(ticket) = CACHE.begin(key.clone())
            {
                let encrypted = encrypted.clone();
                let bearer = crate::global_database::run_isolated(move || {
                    open_store()?.open_api_key(&encrypted).map_err(|_| unavailable())
                })
                .await
                .map_err(|_| unavailable())??;
                ticket.finish(opencode_console_key::discover(&bearer).await);
            }
            return Ok(api_key_catalog(key));
        }
        if key.method_id == kimi_code::METHOD_ID {
            let ConnectionCredential::ApiKey { encrypted, target: Some(target) } =
                &selection.credential
            else {
                return Ok(ConnectionCatalog::Unavailable);
            };
            let public = provider_model_cache::snapshot().await;
            let Some(endpoint) = kimi_code::endpoint(&public, &key.provider_id)
                .filter(|api| api.url == target.url && api.adapter == target.adapter)
            else {
                return Ok(ConnectionCatalog::Unavailable);
            };
            key.endpoint_revision = Some((endpoint.url.clone(), endpoint.adapter.clone()));
            if discover
                && (refresh
                    || CACHE
                        .read(&key)
                        .is_none_or(|snapshot| !snapshot.is_fresh(GRANT_TTL, RETRY_DELAY)))
                && let Some(ticket) = CACHE.begin(key.clone())
            {
                let encrypted = encrypted.clone();
                let bearer = crate::global_database::run_isolated(move || {
                    open_store()?.open_api_key(&encrypted).map_err(|_| unavailable())
                })
                .await
                .map_err(|_| unavailable())??;
                ticket.finish(
                    kimi_code::discover(&public, &key.provider_id, &endpoint, &bearer).await,
                );
            }
            return Ok(api_key_catalog(key));
        }
        if key.provider_id == azure_key::PROVIDER {
            return azure_key_catalog(config, key, selection, discover, refresh).await;
        }
        let api_key = match &selection.credential {
            credential @ ConnectionCredential::PoeOAuth { .. }
                if key.method_id == poe_oauth::METHOD_ID =>
            {
                if poe_oauth::check(credential).is_err() {
                    return Ok(ConnectionCatalog::Unavailable);
                }
                Some((poe_oauth::endpoint(), None))
            }
            ConnectionCredential::Environment if key.method_id == environment_key::METHOD_ID => {
                let owner = ConnectionOwner { tenant, host: LOCAL_HOST_ID, directory };
                let Ok((revision, endpoint, bearer)) = environment_key::catalog(&owner, selection)
                else {
                    return Ok(ConnectionCatalog::Unavailable);
                };
                key.binding_revision = revision;
                Some((endpoint, Some(bearer)))
            }
            ConnectionCredential::ApiKey { target, .. }
                if key.method_id == gateway_provider::API_KEY_METHOD_ID =>
            {
                let catalog = provider_model_cache::snapshot().await;
                let endpoint = manual_key::target(config, &catalog, &key.provider_id).ok().filter(
                    |endpoint| match target {
                        Some(target) => {
                            endpoint.url == target.url && endpoint.adapter == target.adapter
                        }
                        None => {
                            key.provider_id != kuae_coding::PROVIDER
                                && key.provider_id != vertex_express_key::PROVIDER
                                && !stepfun_plan::PROVIDERS.contains(&key.provider_id.as_str())
                                && key.provider_id != bedrock_key::PROVIDER
                                && xiaomi_token::region(&key.provider_id).is_none()
                                && (key.provider_id != openrouter_key::PROVIDER
                                    || endpoint.url == openrouter_key::BASE)
                        }
                    },
                );
                let Some(endpoint) = endpoint else {
                    return Ok(ConnectionCatalog::Unavailable);
                };
                Some((endpoint, None))
            }
            _ => None,
        };
        if let Some((endpoint, environment_key)) = api_key {
            if key.provider_id == vertex_express_key::PROVIDER {
                if vertex_express_key::target(config.providers.get(&key.provider_id)).is_err() {
                    return Ok(ConnectionCatalog::Unavailable);
                }
                return Ok(ConnectionCatalog::Selected {
                    key,
                    snapshot: ConnectionCatalogSnapshot::static_models(
                        vertex_express_key::catalog(endpoint),
                    ),
                    public_metadata: None,
                    profile: None,
                });
            }
            if stepfun_plan::PROVIDERS.contains(&key.provider_id.as_str()) {
                let public = provider_model_cache::snapshot().await;
                let Some(provider) = public.providers.get(&key.provider_id) else {
                    return Ok(ConnectionCatalog::Unavailable);
                };
                return Ok(ConnectionCatalog::Selected {
                    key,
                    snapshot: ConnectionCatalogSnapshot::static_models(stepfun_plan::catalog(
                        provider, endpoint,
                    )),
                    public_metadata: None,
                    profile: None,
                });
            }
            key.endpoint_revision = Some((endpoint.url.clone(), endpoint.adapter.clone()));
            let cached = CACHE.read(&key);
            use super::super::connections::opencode_go;
            let renewal_allowed = renew == Some(&key)
                && matches!(
                    &selection.credential,
                    ConnectionCredential::ApiKey { target: Some(_), .. }
                )
                && key.method_id == gateway_provider::API_KEY_METHOD_ID
                && key.provider_id != opencode_go::PROVIDER
                && key.provider_id != kuae_coding::PROVIDER
                && key.provider_id != bedrock_key::PROVIDER
                && key.provider_id != scnet_token::PROVIDER
                && key.provider_id != tencent_coding::PROVIDER
                && tencent_token::base(&key.provider_id).is_none()
                && xiaomi_token::region(&key.provider_id).is_none()
                && minimax_token::base(&key.provider_id).is_none()
                && !alibaba_coding::PROVIDERS.contains(&key.provider_id.as_str())
                && alibaba_token::base(&key.provider_id).is_none()
                && key.provider_id != openrouter_key::PROVIDER
                && key.provider_id != volcengine_coding::PROVIDER;
            if renewal_allowed
                && let Some(ticket) = CACHE.begin_renewal(key.clone(), GRANT_TTL, RETRY_DELAY)
            {
                renew_manual_grant(key.clone(), selection.clone(), endpoint, ticket).await?;
                return Ok(api_key_catalog(key));
            }
            if discover
                && (refresh
                    || cached
                        .as_ref()
                        .is_none_or(|snapshot| !snapshot.is_fresh(GRANT_TTL, RETRY_DELAY)))
                && let Some(ticket) = CACHE.begin(key.clone())
            {
                if key.provider_id == opencode_go::PROVIDER {
                    let catalog = provider_model_cache::snapshot().await;
                    let grants = match catalog.providers.get(opencode_go::PROVIDER) {
                        Some(provider) => opencode_go::discover(provider).await,
                        None => None,
                    };
                    ticket.finish(grants);
                    return Ok(api_key_catalog(key));
                }
                if key.provider_id == kuae_coding::PROVIDER {
                    let catalog = provider_model_cache::snapshot().await;
                    let grants = catalog
                        .providers
                        .get(kuae_coding::PROVIDER)
                        .and_then(|provider| kuae_coding::catalog(provider, &endpoint));
                    ticket.finish(grants);
                    return Ok(api_key_catalog(key));
                }
                let bearer = if let Some(bearer) = environment_key {
                    bearer
                } else if let ConnectionCredential::ApiKey { encrypted, .. }
                | ConnectionCredential::PoeOAuth { encrypted, .. } = &selection.credential
                {
                    let encrypted = encrypted.clone();
                    crate::global_database::run_isolated(move || {
                        open_store()?.open_api_key(&encrypted).map_err(|_| unavailable())
                    })
                    .await
                    .map_err(|_| unavailable())??
                } else {
                    return Err(unavailable());
                };
                if key.provider_id == bedrock_key::PROVIDER {
                    ticket.finish(bedrock_key::discover(&endpoint, &bearer).await);
                    return Ok(api_key_catalog(key));
                }
                if key.provider_id == scnet_token::PROVIDER {
                    let catalog = provider_model_cache::snapshot().await;
                    let grants = match catalog.providers.get(scnet_token::PROVIDER) {
                        Some(provider) => scnet_token::discover(provider, &endpoint, &bearer).await,
                        None => None,
                    };
                    ticket.finish(grants);
                    return Ok(api_key_catalog(key));
                }
                if !tencent_coding::accepts_key(&key.provider_id, &bearer) {
                    ticket.finish(None);
                    return Ok(api_key_catalog(key));
                }
                if key.provider_id == tencent_coding::PROVIDER {
                    let catalog = provider_model_cache::snapshot().await;
                    let grants = catalog
                        .providers
                        .get(tencent_coding::PROVIDER)
                        .and_then(|provider| tencent_coding::catalog(provider, &endpoint));
                    ticket.finish(grants);
                    return Ok(api_key_catalog(key));
                }
                if !xiaomi_token::accepts_key(&key.provider_id, &bearer) {
                    ticket.finish(None);
                    return Ok(api_key_catalog(key));
                }
                if xiaomi_token::region(&key.provider_id).is_some() {
                    let catalog = provider_model_cache::snapshot().await;
                    let grants = match catalog.providers.get(&key.provider_id) {
                        Some(provider) => {
                            super::super::connections::xiaomi_token::discover(
                                provider, &endpoint, &bearer,
                            )
                            .await
                        }
                        None => None,
                    };
                    ticket.finish(grants);
                    return Ok(api_key_catalog(key));
                }
                if !tencent_token::accepts_key(&key.provider_id, &bearer) {
                    ticket.finish(None);
                    return Ok(api_key_catalog(key));
                }
                if tencent_token::base(&key.provider_id).is_some() {
                    let catalog = provider_model_cache::snapshot().await;
                    let grants = catalog
                        .providers
                        .get(&key.provider_id)
                        .and_then(|provider| tencent_token::catalog(provider, &endpoint));
                    ticket.finish(grants);
                    return Ok(api_key_catalog(key));
                }
                if minimax_token::base(&key.provider_id).is_some() {
                    let catalog = provider_model_cache::snapshot().await;
                    let grants = match catalog.providers.get(&key.provider_id) {
                        Some(provider) => {
                            minimax_token::discover(provider, &endpoint, &bearer).await
                        }
                        None => None,
                    };
                    ticket.finish(grants);
                    return Ok(api_key_catalog(key));
                }
                if !alibaba_coding::accepts_key(&key.provider_id, &bearer) {
                    ticket.finish(None);
                    return Ok(api_key_catalog(key));
                }
                if alibaba_coding::PROVIDERS.contains(&key.provider_id.as_str()) {
                    let catalog = provider_model_cache::snapshot().await;
                    let grants = catalog
                        .providers
                        .get(&key.provider_id)
                        .and_then(|provider| alibaba_coding::catalog(provider, &endpoint));
                    ticket.finish(grants);
                    return Ok(api_key_catalog(key));
                }
                let model_ids = if key.provider_id == openrouter_key::PROVIDER {
                    openrouter_key::discover(&endpoint, &bearer).await
                } else if alibaba_token::base(&key.provider_id).is_some() {
                    let catalog = provider_model_cache::snapshot().await;
                    match catalog.providers.get(&key.provider_id) {
                        Some(provider) => {
                            alibaba_token::discover(provider, &endpoint, &bearer).await
                        }
                        None => None,
                    }
                } else if key.provider_id == volcengine_coding::PROVIDER {
                    let catalog = provider_model_cache::snapshot().await;
                    let public = catalog.providers.get(volcengine_coding::PROVIDER);
                    manual_key::discover(&endpoint, &bearer).await.zip(public).map(
                        |(mut model_ids, public)| {
                            model_ids.retain(|id| public.models.contains_key(id));
                            model_ids
                        },
                    )
                } else if key.method_id == gateway_provider::API_KEY_METHOD_ID
                    || key.method_id == poe_oauth::METHOD_ID
                {
                    manual_key::discover(&endpoint, &bearer).await
                } else {
                    provider_model_discovery::discover_openai_compatible_models(
                        &endpoint.url,
                        Some(&bearer),
                    )
                    .await
                    .ok()
                    .map(|ids| ids.into_iter().collect())
                };
                ticket.finish(model_ids.map(|model_ids| AuthorizedModels {
                    model_ids,
                    endpoint: Some(endpoint),
                    overrides: Default::default(),
                }));
            }
        }
        Ok(api_key_catalog(key))
    }

    async fn azure_key_catalog(
        config: &Config,
        mut key: ConnectionCatalogKey,
        selection: &SelectedConnection,
        discover: bool,
        refresh: bool,
    ) -> Result<ConnectionCatalog, Error> {
        let Ok(target) = azure_key::target(config) else {
            return Ok(ConnectionCatalog::Unavailable);
        };
        let (environment, encrypted) = match &selection.credential {
            ConnectionCredential::ApiKey { encrypted, target: Some(saved) }
                if key.method_id == gateway_provider::API_KEY_METHOD_ID
                    && saved.url == target.as_str() =>
            {
                (None, Some(encrypted))
            }
            ConnectionCredential::Environment if key.method_id == environment_key::METHOD_ID => {
                let owner = ConnectionOwner {
                    tenant: &key.scope,
                    host: LOCAL_HOST_ID,
                    directory: &key.directory,
                };
                let Ok((revision, bearer)) =
                    azure_key::environment(&owner, &selection.revision, &target)
                else {
                    return Ok(ConnectionCatalog::Unavailable);
                };
                key.binding_revision = revision;
                (Some(bearer), None)
            }
            _ => return Ok(ConnectionCatalog::Unavailable),
        };
        use sha2::{Digest, Sha256};
        let provider_config = serde_json::to_vec(&config.providers.get(azure_key::PROVIDER))
            .map_err(|_| unavailable())?;
        key.endpoint_revision =
            Some((target.as_str().into(), hex::encode(Sha256::digest(provider_config))));
        if discover
            && (refresh
                || CACHE
                    .read(&key)
                    .is_none_or(|snapshot| !snapshot.is_fresh(GRANT_TTL, RETRY_DELAY)))
            && let Some(ticket) = CACHE.begin(key.clone())
        {
            let bearer = if let Some(bearer) = environment {
                bearer
            } else if let Some(encrypted) = encrypted.cloned() {
                crate::global_database::run_isolated(move || {
                    open_store()?.open_api_key(&encrypted).map_err(|_| unavailable())
                })
                .await
                .map_err(|_| unavailable())??
            } else {
                return Err(unavailable());
            };
            let public = provider_model_cache::snapshot().await;
            if let Some((models, metadata)) =
                azure_key::discover(&target, &bearer, config, &public).await
            {
                ticket.finish_with_public_models(models, metadata);
            } else {
                ticket.finish(None);
            }
        }
        Ok(api_key_catalog(key))
    }

    fn api_key_catalog(key: ConnectionCatalogKey) -> ConnectionCatalog {
        let snapshot = CACHE
            .read(&key)
            .filter(|snapshot| snapshot.is_pending() || snapshot.is_fresh(GRANT_TTL, RETRY_DELAY))
            .unwrap_or_default();
        ConnectionCatalog::Selected { key, snapshot, public_metadata: None, profile: None }
    }

    #[cfg(unix)]
    async fn managed_copilot_catalog(
        mut key: ConnectionCatalogKey,
        selection: SelectedConnection,
        discover: bool,
        refresh: bool,
    ) -> Result<ConnectionCatalog, Error> {
        let scope = key.scope.clone();
        let directory = key.directory.clone();
        let account = crate::global_database::run_isolated(move || {
            super::super::connections::copilot_catalog_account(selection, scope, directory)
        })
        .await
        .map_err(|_| unavailable())?;
        let Ok(account) = account else {
            return Ok(ConnectionCatalog::Unavailable);
        };
        key.binding_revision = account.revision.clone();
        if discover
            && (refresh
                || CACHE
                    .read(&key)
                    .is_none_or(|snapshot| !snapshot.is_fresh(GRANT_TTL, RETRY_DELAY)))
            && let Some(ticket) = CACHE.begin(key.clone())
        {
            ticket.finish(account.models().await.ok());
        }
        let snapshot = CACHE
            .read(&key)
            .filter(|snapshot| snapshot.is_pending() || snapshot.is_fresh(GRANT_TTL, RETRY_DELAY))
            .unwrap_or_default();
        Ok(ConnectionCatalog::Selected { key, snapshot, public_metadata: None, profile: None })
    }

    async fn gitlab_catalog(
        mut key: ConnectionCatalogKey,
        discover: bool,
        refresh: bool,
    ) -> Result<ConnectionCatalog, Error> {
        let scope = key.scope.clone();
        let directory = key.directory.clone();
        let id = key.connection_id.clone();
        let account = crate::global_database::run_isolated(move || {
            gitlab_oauth::Account::selected(&scope, &directory, &id)
        })
        .await
        .map_err(|_| unavailable())?;
        let Ok(account) = account else {
            return Ok(ConnectionCatalog::Unavailable);
        };
        key.binding_revision.clone_from(&account.revision);
        if discover
            && (refresh
                || CACHE
                    .read(&key)
                    .is_none_or(|snapshot| !snapshot.is_fresh(GRANT_TTL, RETRY_DELAY)))
            && let Some(ticket) = CACHE.begin(key.clone())
        {
            ticket.finish(account.models().await.ok());
        }
        let snapshot = CACHE
            .read(&key)
            .filter(|snapshot| snapshot.is_pending() || snapshot.is_fresh(GRANT_TTL, RETRY_DELAY))
            .unwrap_or_default();
        Ok(ConnectionCatalog::Selected { key, snapshot, public_metadata: None, profile: None })
    }

    fn subscription_discovery(
        key: &ConnectionCatalogKey,
        discover: bool,
        refresh: bool,
        renew: bool,
    ) -> Option<ConnectionDiscovery<'static>> {
        if renew {
            return CACHE.begin_renewal(key.clone(), GRANT_TTL, RETRY_DELAY);
        }
        if !discover {
            return None;
        }
        if refresh {
            CACHE.begin(key.clone())
        } else {
            CACHE.begin_if_stale(key.clone(), GRANT_TTL, RETRY_DELAY)
        }
    }

    async fn chatgpt_catalog(
        key: ConnectionCatalogKey,
        discover: bool,
        refresh: bool,
        renew: bool,
    ) -> Result<ConnectionCatalog, Error> {
        if !chatgpt::available_locally() {
            return Ok(ConnectionCatalog::Unavailable);
        }
        let scope = key.scope.clone();
        let directory = key.directory.clone();
        let connection_id = key.connection_id.clone();
        let account = super::super::connections::on_storage_thread(move || {
            chatgpt::catalog_account(&scope, &directory, &connection_id)
        })
        .await;
        let Ok(account) = account else {
            CACHE.invalidate(&key);
            return Ok(ConnectionCatalog::Unavailable);
        };
        let profile = SubscriptionProfile::ChatGpt;
        if let Some(ticket) = subscription_discovery(&key, discover, refresh, renew) {
            let grants = match account.access_token().await {
                Ok(token) => chatgpt::models(&token).await.map_err(|error| ("model_list", error)),
                Err(error) => Err(("access_token", error)),
            };
            match grants {
                Ok(model_ids) => ticket.finish(Some(AuthorizedModels::with_endpoint(
                    model_ids,
                    ApiInfo {
                        id: String::new(),
                        url: chatgpt::API_BASE.into(),
                        adapter: "openai-responses".into(),
                        protocols: None,
                    },
                ))),
                Err((stage, error)) => {
                    let status = error.status.as_u16();
                    tracing::warn!(stage, status, "ChatGPT account model discovery failed");
                    ticket.finish_failed(status)
                }
            };
        }
        let snapshot = if discover || renew {
            CACHE.read_after_discovery(&key).await
        } else {
            CACHE.read(&key)
        }
        .filter(|snapshot| snapshot.is_pending() || snapshot.is_fresh(GRANT_TTL, RETRY_DELAY))
        .unwrap_or_default();
        let metadata = if discover {
            provider_model_cache::subscription_snapshot(profile, refresh).await
        } else {
            provider_model_cache::cached_subscription_snapshot(profile).await
        };
        Ok(ConnectionCatalog::Selected {
            key,
            snapshot,
            public_metadata: Some(metadata),
            profile: Some(profile),
        })
    }

    #[cfg(target_os = "macos")]
    async fn managed_codex_catalog(
        key: ConnectionCatalogKey,
        discover: bool,
        refresh: bool,
        renew: bool,
    ) -> Result<ConnectionCatalog, Error> {
        let account = managed_codex::catalog_account(
            key.scope.clone(),
            key.directory.clone(),
            key.connection_id.clone(),
            key.binding_revision.clone(),
        )
        .await;
        let Ok(account) = account else {
            CACHE.invalidate(&key);
            return Ok(ConnectionCatalog::Unavailable);
        };
        let profile = SubscriptionProfile::Codex;
        let metadata = if discover || renew {
            provider_model_cache::subscription_snapshot(profile, refresh).await
        } else {
            provider_model_cache::cached_subscription_snapshot(profile).await
        };
        if let Some(public_provider) = metadata
            .providers
            .get(profile.provider_id())
            .filter(|provider| !provider.models.is_empty())
            && let Some(ticket) = subscription_discovery(&key, discover, refresh, renew)
        {
            let grants = account
                .models()
                .await
                .inspect_err(|status| {
                    tracing::warn!(
                        status = status.as_u16(),
                        "Codex account model discovery failed"
                    );
                })
                .ok()
                .map(|mut model_ids| {
                    model_ids.retain(|id| public_provider.models.contains_key(id));
                    AuthorizedModels::with_endpoint(
                        model_ids,
                        ApiInfo {
                            id: String::new(),
                            url: managed_codex::API_BASE.into(),
                            adapter: "openai-responses".into(),
                            protocols: None,
                        },
                    )
                });
            ticket.finish(grants);
        }
        let snapshot = if discover || renew {
            CACHE.read_after_discovery(&key).await
        } else {
            CACHE.read(&key)
        }
        .filter(|snapshot| snapshot.is_pending() || snapshot.is_fresh(GRANT_TTL, RETRY_DELAY))
        .unwrap_or_default();
        Ok(ConnectionCatalog::Selected {
            key,
            snapshot,
            public_metadata: Some(metadata),
            profile: Some(profile),
        })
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

pub(crate) async fn renew_connection_grant(
    config: Config,
    expected: agent_provider::model_catalog::ConnectionCatalogKey,
) -> Result<(), Error> {
    #[cfg(not(target_arch = "wasm32"))]
    return connections::renew(config, expected).await;
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (config, expected);
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) async fn expire_grant_for_test(model: &agent_provider::provider::Model) {
    connections::expire_grant(model).await;
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn with_renewal_barrier_for_test<F: std::future::Future>(
    barrier: std::sync::Arc<(tokio::sync::Notify, tokio::sync::Notify)>,
    future: F,
) -> impl std::future::Future<Output = F::Output> {
    connections::RENEWAL_BEFORE_SEND.scope(barrier, future)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn read(config: &Config) -> Result<DeploymentCatalogs, Error> {
    let config = config.clone();
    let tenant = crate::session::ui_store::current_tenant_scope();
    crate::global_database::run_isolated(move || {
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

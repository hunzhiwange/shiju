use super::model_catalog;
use agent_auth as auth;
use agent_config::runtime as config;
use agent_env as env;
use agent_log as log;
use agent_project::instance;
#[cfg(not(target_arch = "wasm32"))]
use provider_model_discovery::{discover_and_merge_provider, is_real_bearer};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock};

pub use model_state::{
    State, as_string_map, builtin_model_limit, default_model_capabilities, from_models_dev_model,
    from_models_dev_provider, normalize_adapter, resolve_model_capabilities, resolve_model_limit,
};
pub use model_types::{
    ApiInfo, Capabilities, CapabilityIO, Info, InterleavedCapability, Model, ModelCost,
    ModelCostCache, ModelCostOver200k, ModelLimit, ModelNotFoundError, ParsedModelRef,
    ProviderSource, default_adapter,
};
pub use model_types::{parse_model, sort};

static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    log::create(Some({
        let mut m = Map::new();
        m.insert("service".to_string(), Value::String("provider".to_string()));
        m
    }))
});

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct ConfigFingerprint(u64);

#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    #[error("模型配置读取失败：{0}")]
    Configuration(#[from] config::Error),
    #[error(transparent)]
    ModelNotFound(#[from] ModelNotFoundError),
    #[error("识矩模型发现失败：{0}")]
    ShijuDiscovery(&'static str),
    #[error("供应商 {0} 需要通过当前授权连接推理，请重新选择连接")]
    ConnectionRequired(String),
    #[error("当前连接无法使用模型 {provider_id}/{model_id}，请重新选择模型")]
    ConnectionModelUnavailable { provider_id: String, model_id: String },
    #[error("Could not load models from the selected {provider_id} connection (HTTP {status})")]
    ConnectionDiscoveryFailed { provider_id: String, status: u16 },
}

struct CatalogSnapshot {
    fingerprint: ConfigFingerprint,
    filtered: State,
    settings: State,
    defaults: HashMap<String, String>,
    configured_default: Option<String>,
    connection_versions: model_catalog::ConnectionCatalogVersions,
}

impl CatalogSnapshot {
    fn current_connection(&self, provider_id: &str) -> Option<&str> {
        Some(self.connection_versions.get(provider_id)?.as_ref()?.key.connection_id.as_str())
    }
}

type CatalogCell = tokio::sync::Mutex<Option<Arc<CatalogSnapshot>>>;

fn provider_scope_key() -> String {
    let tenant = (host().current_tenant_scope)();
    serde_json::to_string(&(&tenant, tenant.user_id(), instance::directory()))
        .expect("serializable provider scope")
}

#[cfg(any(test, feature = "test-support"))]
tokio::task_local! {
    pub static CONFIG_READ_BOUNDARY: Arc<dyn Fn() -> agent_project::BoxFuture<()> + Send + Sync>;
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static CONFIG_READ_FAILURES: std::cell::RefCell<std::collections::VecDeque<std::io::ErrorKind>> = const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
}

#[cfg(any(test, feature = "test-support"))]
pub fn with_config_read_failures<T>(
    failures: &[std::io::ErrorKind],
    run: impl FnOnce() -> T,
) -> T {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            CONFIG_READ_FAILURES.with(|faults| faults.borrow_mut().clear());
        }
    }
    CONFIG_READ_FAILURES.with(|faults| *faults.borrow_mut() = failures.iter().copied().collect());
    let _reset = Reset;
    run()
}

async fn provider_config() -> Result<config::Config, config::Error> {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(kind) = CONFIG_READ_FAILURES.with(|faults| faults.borrow_mut().pop_front()) {
        return Err(config::Error::Io(std::io::Error::new(kind, "isolated catalog storage read")));
    }
    let tenant = (host().current_tenant_scope)();
    let directory = instance::directory();
    let result = if directory.is_empty() {
        config::get_global_for_tenant(&tenant).await
    } else {
        config::get_project_for_tenant(&tenant, std::path::Path::new(&directory)).await
    };
    #[cfg(any(test, feature = "test-support"))]
    if let Ok(boundary) = CONFIG_READ_BOUNDARY.try_with(Arc::clone) {
        boundary().await;
    }
    result
}

fn instance_state()
-> impl Fn() -> agent_project::BoxFuture<Arc<CatalogCell>> + Send + Sync + 'static {
    agent_project::state::create(
        provider_scope_key,
        "provider_catalog",
        || async { CatalogCell::new(None) },
        None::<fn(Arc<CatalogCell>) -> agent_project::BoxFuture<()>>,
    )
}

async fn catalog_state_with_discovery(
    refresh: bool,
    accounts: AmbientAccounts,
) -> Result<Arc<CatalogSnapshot>, CatalogError> {
    let discover_accounts = !matches!(accounts, AmbientAccounts::Read);
    let share_runtime_cache = !matches!(accounts, AmbientAccounts::Excluded);
    let cell = instance_state()().await;
    let mut cached = cell.lock().await;
    let mut config = provider_config().await?;
    let mut catalogs = (host().read_catalogs)(config.clone()).await?;
    let mut connections = read_connections(&config, false, false).await?;
    let mut connection_versions = connection_versions_for(&connections);
    if discover_accounts && !connections.is_empty() {
        let mut force = refresh;
        loop {
            drop(cached);
            let discovered = read_connections(&config, true, force).await?;
            cached = cell.lock().await;
            let latest_config = provider_config().await?;
            let config_changed = latest_config.providers != config.providers
                || latest_config.default_model != config.default_model;
            if config_changed {
                config = latest_config;
            }
            catalogs = (host().read_catalogs)(config.clone()).await?;
            connections = read_connections(&config, false, false).await?;
            let latest_versions = connection_versions_for(&connections);
            let bindings_changed =
                connection_bindings(&connection_versions).ne(connection_bindings(&latest_versions));
            connection_versions = latest_versions;
            if !config_changed
                && !bindings_changed
                && connection_versions == connection_versions_for(&discovered)
            {
                break;
            }
            force = false;
        }
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    if share_runtime_cache && !connections.contains_key("shiju") {
        config_fingerprint(&config)
    } else {
        config_fingerprint_with_shiju_auth(&config, None)
    }
    .hash(&mut hasher);
    config.default_model.hash(&mut hasher);
    for revision in model_catalog::revisions(&catalogs) {
        revision.hash(&mut hasher);
    }
    let fingerprint = ConfigFingerprint(hasher.finish());
    if refresh
        || !share_runtime_cache
        || cached.as_ref().is_none_or(|state| {
            state.fingerprint != fingerprint || state.connection_versions != connection_versions
        })
    {
        let configured_default = config.default_model.clone();
        let configured = load_provider_overrides(config.clone());
        let mut settings =
            build_state_from_config(config, false, refresh, accounts, &connections).await?;
        let mut defaults = model_catalog::project_runtime(&mut settings, &catalogs);
        let mut runtime = runtime_baseline(&settings, &connections);
        model_catalog::project_aliases(&mut settings, &catalogs);
        model_catalog::project_connections(&mut runtime, &mut settings, &connections, &configured);
        runtime.providers.retain(|_, provider| {
            provider.models.retain(|_, model| model.status == "active");
            !provider.models.is_empty()
        });
        defaults.retain(|provider, model| {
            runtime
                .providers
                .get(provider)
                .is_some_and(|provider| provider.models.contains_key(model))
        });
        let snapshot = Arc::new(CatalogSnapshot {
            fingerprint,
            filtered: runtime,
            settings,
            defaults,
            configured_default,
            connection_versions,
        });
        if matches!(accounts, AmbientAccounts::Discover) {
            *cached = Some(snapshot.clone());
        }
        return Ok(snapshot);
    }
    Ok(cached.as_ref().expect("successful catalog initialization").clone())
}

fn runtime_baseline(settings: &State, connections: &model_catalog::ConnectionCatalogs) -> State {
    let mut runtime = State::default();
    for (id, provider) in &settings.providers {
        // Connection projection can activate disabled models. Other providers only
        // need their active models; keep the full catalog in settings alone.
        if connections.contains_key(id) {
            runtime.providers.insert(id.clone(), provider.clone());
            continue;
        }
        let models: HashMap<_, _> = provider.models.iter()
            .filter(|(_, model)| model.status == "active")
            .map(|(id, model)| (id.clone(), model.clone()))
            .collect();
        if !models.is_empty() {
            runtime.providers.insert(id.clone(), Info {
                id: provider.id.clone(),
                name: provider.name.clone(),
                source: provider.source.clone(),
                env: provider.env.clone(),
                key: provider.key.clone(),
                options: provider.options.clone(),
                models,
            });
        }
    }
    runtime
}

fn connection_versions_for(
    connections: &model_catalog::ConnectionCatalogs,
) -> model_catalog::ConnectionCatalogVersions {
    connections.iter().map(|(id, catalog)| (id.clone(), catalog.version())).collect()
}

fn connection_bindings(
    versions: &model_catalog::ConnectionCatalogVersions,
) -> impl Iterator<Item = (&str, Option<&model_catalog::ConnectionCatalogKey>)> {
    versions.iter().map(|(id, version)| (id.as_str(), version.as_ref().map(|version| &version.key)))
}

type ReadConnections =
    fn(
        config::Config,
        bool,
        bool,
    ) -> agent_project::BoxFuture<Result<model_catalog::ConnectionCatalogs, config::Error>>;

#[cfg(test)]
tokio::task_local! {
    pub(crate) static CONNECTION_CATALOG_BOUNDARY: Arc<dyn Fn(bool, bool)
        -> agent_project::BoxFuture<Result<model_catalog::ConnectionCatalogs, config::Error>> + Send + Sync>;
}

async fn read_connections(
    config: &config::Config,
    discover: bool,
    refresh: bool,
) -> Result<model_catalog::ConnectionCatalogs, config::Error> {
    #[cfg(test)]
    if let Ok(boundary) = CONNECTION_CATALOG_BOUNDARY.try_with(Arc::clone) {
        return boundary(discover, refresh).await;
    }
    match installed_host().1 {
        Some(read) => read(config.clone(), discover, refresh).await,
        None => Ok(model_catalog::ConnectionCatalogs::new()),
    }
}

async fn catalog_state(refresh: bool) -> Result<Arc<CatalogSnapshot>, CatalogError> {
    catalog_state_with_discovery(refresh, AmbientAccounts::Discover).await
}

pub async fn list_without_account_discovery() -> Result<HashMap<String, Info>, CatalogError> {
    Ok(catalog_state_with_discovery(false, AmbientAccounts::Read).await?.filtered.providers.clone())
}

pub async fn list() -> Result<HashMap<String, Info>, CatalogError> {
    Ok(catalog_state(false).await?.filtered.providers.clone())
}

pub async fn list_for_execution(
    requested_provider: Option<&str>,
) -> Result<HashMap<String, Info>, CatalogError> {
    let snapshot = catalog_state(false).await?;
    if let Some(provider_id) = requested_provider
        && let Some(Some(version)) = snapshot.connection_versions.get(provider_id)
        && let Some(status) = version.discovery_status
    {
        return Err(CatalogError::ConnectionDiscoveryFailed {
            provider_id: provider_id.into(),
            status,
        });
    }
    Ok(snapshot.filtered.providers.clone())
}

pub async fn list_for_settings() -> Result<HashMap<String, Info>, CatalogError> {
    Ok(catalog_state(false).await?.settings.providers.clone())
}

pub async fn settings_provider_list(
    refresh: bool,
) -> Result<(HashMap<String, Info>, HashMap<String, String>), CatalogError> {
    let snapshot = catalog_state_with_discovery(refresh, AmbientAccounts::Excluded).await?;
    Ok((snapshot.settings.providers.clone(), snapshot.defaults.clone()))
}

pub async fn settings_provider_list_for_local_gateway(
    refresh: bool,
) -> Result<(HashMap<String, Info>, HashMap<String, String>), CatalogError> {
    let snapshot = catalog_state(refresh).await?;
    Ok((snapshot.settings.providers.clone(), snapshot.defaults.clone()))
}

pub async fn settings_catalog(
    refresh: bool,
    allow_local_credentials: bool,
) -> Result<(HashMap<String, Info>, HashMap<String, String>, Option<String>), CatalogError> {
    let snapshot = if allow_local_credentials {
        catalog_state(refresh).await?
    } else {
        catalog_state_with_discovery(refresh, AmbientAccounts::Excluded).await?
    };
    let default_model = catalog_default_model(&snapshot).ok()
        .map(|model| format!("{}/{}", model.provider_id, model.model_id));
    Ok((snapshot.settings.providers.clone(), snapshot.defaults.clone(), default_model))
}

pub async fn invalidate_cache() {
    *instance_state()().await.lock().await = None;
}

pub fn config_fingerprint(config: &config::Config) -> ConfigFingerprint {
    config_fingerprint_with_shiju_auth(config, auth::get("shiju").as_ref())
}

pub fn config_fingerprint_with_shiju_auth(
    config: &config::Config,
    shiju_auth: Option<&auth::Info>,
) -> ConfigFingerprint {
    let payload = serde_json::to_vec(&config.providers).unwrap_or_default();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    payload.hash(&mut hasher);
    serde_json::to_vec(&shiju_auth).unwrap_or_default().hash(&mut hasher);
    ConfigFingerprint(hasher.finish())
}

pub async fn get_provider(provider_id: &str) -> Result<Option<Info>, CatalogError> {
    let snapshot = catalog_state(false).await?;
    if snapshot.connection_versions.contains_key(provider_id) {
        return Err(CatalogError::ConnectionRequired(provider_id.to_owned()));
    }
    Ok(snapshot.filtered.providers.get(provider_id).cloned())
}

pub async fn get_provider_for_connection(
    provider_id: &str,
    connection_id: &str,
) -> Result<Option<Info>, CatalogError> {
    let mut snapshot = catalog_state_with_discovery(false, AmbientAccounts::Read).await?;
    if snapshot.current_connection(provider_id) != Some(connection_id) {
        return Err(CatalogError::ConnectionRequired(provider_id.to_owned()));
    }
    if snapshot
        .connection_versions
        .get(provider_id)
        .and_then(Option::as_ref)
        .is_some_and(|version| version.needs_account_discovery)
    {
        snapshot = catalog_state(false).await?;
        if snapshot.current_connection(provider_id) != Some(connection_id) {
            return Err(CatalogError::ConnectionRequired(provider_id.to_owned()));
        }
    }
    Ok(snapshot.filtered.providers.get(provider_id).cloned())
}

pub async fn get_provider_for_bound_model(
    provider_id: &str,
    model_id: &str,
    connection: &model_types::ModelConnectionRef,
    api: &ApiInfo,
) -> Result<Option<Info>, CatalogError> {
    let snapshot = catalog_state_with_discovery(false, AmbientAccounts::Read).await?;
    if snapshot.current_connection(provider_id) != Some(connection.id.as_str()) {
        return Err(CatalogError::ConnectionRequired(provider_id.to_owned()));
    }
    let provider = snapshot.filtered.providers.get(provider_id);
    let Some(version) = snapshot.connection_versions.get(provider_id).and_then(Option::as_ref)
    else {
        return Ok(provider.cloned());
    };
    if version.key.binding_revision != connection.revision {
        return Err(CatalogError::ConnectionRequired(provider_id.to_owned()));
    }
    if provider.is_some_and(|provider| provider.models.contains_key(model_id)) {
        return Ok(provider.cloned());
    }
    if !version.needs_account_discovery
        && version.key.endpoint_revision.as_ref().is_none_or(|(url, adapter)| {
            url != &api.url || adapter != &api.adapter
        })
    {
        return Ok(provider.cloned());
    }
    let Some(renew) = installed_host().2 else {
        return Ok(provider.cloned());
    };
    renew(provider_config().await?, version.key.clone()).await?;
    let current = catalog_state_with_discovery(false, AmbientAccounts::Read).await?;
    if current.connection_versions.get(provider_id).and_then(Option::as_ref)
        .is_none_or(|current| current.key != version.key)
    {
        return Err(CatalogError::ConnectionRequired(provider_id.to_owned()));
    }
    Ok(current.filtered.providers.get(provider_id).cloned())
}

pub async fn get_model(provider_id: &str, model_id: &str) -> Result<Model, CatalogError> {
    let snapshot = catalog_state(false).await?;
    find_model_for_selection(&snapshot, provider_id, model_id)
}

pub async fn get_model_for_connection(
    provider_id: &str,
    model_id: &str,
    connection_id: &str,
) -> Result<Model, CatalogError> {
    let snapshot = catalog_state(false).await?;
    if snapshot.current_connection(provider_id) != Some(connection_id) {
        return Err(CatalogError::ConnectionRequired(provider_id.to_owned()));
    }
    find_model_for_selection(&snapshot, provider_id, model_id)
}

fn find_model_for_selection(
    snapshot: &CatalogSnapshot,
    provider_id: &str,
    model_id: &str,
) -> Result<Model, CatalogError> {
    find_model(&snapshot.filtered, provider_id, model_id).map_err(|error| {
        if snapshot.connection_versions.contains_key(provider_id) {
            CatalogError::ConnectionModelUnavailable {
                provider_id: provider_id.to_owned(),
                model_id: model_id.to_owned(),
            }
        } else {
            error
        }
    })
}

fn find_model(state: &State, provider_id: &str, model_id: &str) -> Result<Model, CatalogError> {
    let Some(provider) = state.providers.get(provider_id) else {
        let suggestions =
            suggest(provider_id, state.providers.keys().map(|s| s.as_str()).collect());
        return Err(ModelNotFoundError {
            provider_id: provider_id.to_string(),
            model_id: model_id.to_string(),
            suggestions,
        }
        .into());
    };

    let Some(model) = provider.models.get(model_id).cloned() else {
        let alias_matches =
            provider.models.values().filter(|m| m.api.id == model_id).cloned().collect::<Vec<_>>();

        if alias_matches.len() == 1 {
            return Ok(alias_matches[0].clone());
        }

        let suggestions = if alias_matches.len() > 1 {
            let mut ids = alias_matches.into_iter().map(|m| m.id).collect::<Vec<_>>();
            ids.sort();
            ids.truncate(3);
            ids
        } else {
            suggest(model_id, provider.models.keys().map(|s| s.as_str()).collect())
        };

        return Err(ModelNotFoundError {
            provider_id: provider_id.to_string(),
            model_id: model_id.to_string(),
            suggestions,
        }
        .into());
    };

    Ok(model)
}

pub async fn default_model() -> Result<ParsedModelRef, String> {
    let snapshot = catalog_state(false).await.map_err(|error| error.to_string())?;
    catalog_default_model(&snapshot)
}

fn catalog_default_model(snapshot: &CatalogSnapshot) -> Result<ParsedModelRef, String> {
    let eligible = |model: &Model| {
        model.provider_id != "acp"
            && !matches!(model.api.adapter.trim(), "acp" | "agent-client-protocol" | "agent_client_protocol")
            && model.capabilities.input.text
            && model.capabilities.output.text
    };
    let reference = |model: &Model| ParsedModelRef {
        provider_id: model.provider_id.clone(),
        model_id: model.id.clone(),
    };
    if let Some(configured) = snapshot.configured_default.as_deref().map(str::trim)
        && !model_types::uses_default_model(Some(configured))
    {
        let parsed = parse_model(configured);
        let model = find_model(&snapshot.filtered, &parsed.provider_id, &parsed.model_id)
            .map_err(|error| format!("请重新选择默认模型。{error}"))?;
        if !eligible(&model) {
            return Err("请重新选择支持文本对话的默认模型".into());
        }
        return Ok(reference(&model));
    }

    let mut providers = snapshot.filtered.providers.values().collect::<Vec<_>>();
    providers.sort_by(|a, b| a.id.cmp(&b.id));
    providers.into_iter().find_map(|provider| {
        if let Some(model) = snapshot.defaults.get(&provider.id).and_then(|id| provider.models.get(id))
            && eligible(model)
        {
            return Some(reference(model));
        }
        sort(provider.models.values().filter(|model| eligible(model)).cloned().collect())
            .first()
            .map(reference)
    }).ok_or_else(|| "没有可用的模型".into())
}

pub async fn get_small_model(provider_id: &str) -> Result<Option<Model>, CatalogError> {
    let snapshot = catalog_state(false).await?;
    let state = &snapshot.filtered;
    let Some(provider) = state.providers.get(provider_id) else { return Ok(None) };

    let mut priority = vec![
        "claude-haiku-4-5",
        "claude-haiku-4.5",
        "3-5-haiku",
        "3.5-haiku",
        "gemini-3-flash",
        "gemini-2.5-flash",
        "gpt-5-nano",
    ];

    if provider_id.starts_with("vibewindow") {
        priority = vec!["gpt-5-nano"];
    }

    if provider_id.starts_with("github-copilot") {
        priority.insert(0, "gpt-5-mini");
        priority.insert(1, "claude-haiku-4.5");
    }

    for item in priority {
        for (id, model) in &provider.models {
            if id.contains(item) {
                return Ok(Some(model.clone()));
            }
        }
    }

    Ok(None)
}

pub fn suggest(query: &str, candidates: Vec<&str>) -> Vec<String> {
    let mut scored = candidates
        .into_iter()
        .map(|c| (c, strsim::jaro_winkler(query, c)))
        .filter(|(_, s)| *s > 0.70)
        .collect::<Vec<_>>();

    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    scored.into_iter().take(3).map(|(c, _)| c.to_string()).collect()
}

fn load_provider_overrides(config: config::Config) -> Vec<(String, Value)> {
    config
        .providers
        .into_iter()
        .filter_map(|(provider_id, provider_cfg)| {
            provider_cfg.as_object().map(|obj| (provider_id, Value::Object(obj.clone())))
        })
        .collect()
}

fn unique_provider_api(models: &HashMap<String, Model>) -> Option<(String, String)> {
    let mut api_candidates = models.values().filter_map(|model| {
        let url = model.api.url.trim();
        (!url.is_empty()).then(|| (url.to_string(), model.api.adapter.clone()))
    });
    let first = api_candidates.next()?;
    api_candidates.all(|candidate| candidate == first).then_some(first)
}

#[cfg(any(test, feature = "test-support"))]
pub async fn load_state_impl(apply_enabled_filter: bool) -> State {
    build_state_from_config(
        provider_config().await.expect("test configuration"),
        apply_enabled_filter,
        false,
        AmbientAccounts::Discover,
        &model_catalog::ConnectionCatalogs::new(),
    )
    .await
    .expect("discovery errors fall back to the bundled catalog")
}

#[derive(Clone, Copy)]
enum AmbientAccounts {
    Excluded,
    Read,
    Discover,
}

async fn build_state_from_config(
    config: config::Config,
    apply_enabled_filter: bool,
    refresh: bool,
    accounts: AmbientAccounts,
    connections: &model_catalog::ConnectionCatalogs,
) -> Result<State, CatalogError> {
    #[cfg(target_arch = "wasm32")]
    let _ = refresh;
    super::models::init();
    let mut models_dev = super::models::get().await;
    let gateway_connections = HOST.get().is_some_and(|host| host.1.is_some());
    let catalog_env = gateway_connections.then(|| {
        static BUNDLED: LazyLock<HashSet<String>> = LazyLock::new(|| {
            provider_model_cache::bundled_models("provider_environment")
                .into_values()
                .flat_map(|provider| provider.env)
                .collect()
        });
        let mut variables = (*BUNDLED).clone();
        variables.extend(models_dev.values().flat_map(|provider| provider.env.iter().cloned()));
        variables
    });
    model_catalog::enrich_connection_baselines(&mut models_dev, connections);

    let mut database = models_dev
        .into_iter()
        .map(|(k, v)| (k, from_models_dev_provider(v)))
        .collect::<HashMap<_, _>>();

    let reasoning_model_ids = model_state::catalog_reasoning_model_ids(&database);

    for provider in database.values_mut() {
        for model in provider.models.values_mut() {
            model.status = "disabled".to_string();
        }
    }

    let mut providers: HashMap<String, Info> = HashMap::new();
    let config_providers: Vec<(String, serde_json::Value)> = load_provider_overrides(config);

    for (provider_id, provider) in config_providers.iter() {
        let existing = database.remove(provider_id);

        if existing.is_none() {
            LOGGER.debug(
                "provider_base_missing",
                Some({
                    let mut m = Map::new();
                    m.insert("providerID".to_string(), Value::String(provider_id.to_string()));
                    m
                }),
            );
        }

        let name = provider
            .get("name")
            .and_then(Value::as_str)
            .map(|s| s.to_string())
            .or_else(|| existing.as_ref().map(|p| p.name.clone()))
            .unwrap_or_else(|| provider_id.to_string());

        let env_arr = provider
            .get("env")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect::<Vec<_>>())
            .or_else(|| existing.as_ref().map(|p| p.env.clone()))
            .unwrap_or_default();

        let mut options = existing.as_ref().map(|p| p.options.clone()).unwrap_or_default();
        if let Some(o) = provider.get("options").and_then(Value::as_object) {
            for (k, v) in o {
                options.insert(k.clone(), v.clone());
            }
        }

        let mut models = existing.map(|p| p.models).unwrap_or_default();
        let inherited_api = unique_provider_api(&models);

        if let Some(models_cfg) = provider.get("models").and_then(Value::as_object) {
            for (model_id, model_cfg) in models_cfg {
                let base = models.get(model_id).cloned().or_else(|| {
                    model_cfg
                        .get("id")
                        .and_then(Value::as_str)
                        .and_then(|id| models.get(id).cloned())
                });

                let api_id = model_cfg
                    .get("id")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string())
                    .or_else(|| base.as_ref().map(|m| m.api.id.clone()))
                    .unwrap_or_else(|| model_id.to_string());

                let mut api =
                    base.as_ref().map(|model| model.api.clone()).unwrap_or_else(|| ApiInfo {
                        id: api_id.clone(),
                        url: inherited_api.as_ref().map(|(url, _)| url.clone()).unwrap_or_default(),
                        adapter: inherited_api
                            .as_ref()
                            .map(|(_, adapter)| adapter.clone())
                            .unwrap_or_else(default_adapter),
                        protocols: None,
                    });
                if api.id != api_id {
                    api.protocols = None;
                }
                api.id = api_id;

                let status = model_cfg
                    .get("status")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "disabled".to_string());

                let name = model_cfg
                    .get("name")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string())
                    .or_else(|| base.as_ref().map(|m| m.name.clone()))
                    .unwrap_or_else(|| model_id.to_string());

                let family = model_cfg
                    .get("family")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string())
                    .or_else(|| base.as_ref().and_then(|m| m.family.clone()));

                let release_date = model_cfg
                    .get("release_date")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string())
                    .or_else(|| base.as_ref().map(|m| m.release_date.clone()))
                    .unwrap_or_default();

                let headers = model_cfg
                    .get("headers")
                    .map(as_string_map)
                    .or_else(|| base.as_ref().map(|m| m.headers.clone()))
                    .unwrap_or_default();

                let mut options_model =
                    base.as_ref().map(|m| m.options.clone()).unwrap_or_default();
                if let Some(o) = model_cfg.get("options").and_then(Value::as_object) {
                    for (k, v) in o {
                        options_model.insert(k.clone(), v.clone());
                    }
                }

                let config_limit = model_cfg.get("limit");
                let configured_context = config_limit
                    .and_then(|limit| limit.get("context"))
                    .and_then(Value::as_u64)
                    .filter(|value| *value > 0);
                let configured_input = config_limit
                    .and_then(|limit| limit.get("input"))
                    .and_then(Value::as_u64)
                    .filter(|value| *value > 0);
                let configured_output =
                    config_limit.and_then(|limit| limit.get("output")).and_then(Value::as_u64);
                let limit = model_state::resolve_model_limit_with_base(
                    configured_context,
                    configured_input,
                    configured_output,
                    base.as_ref().map(|model| &model.limit),
                );

                let cap = resolve_model_capabilities(
                    model_cfg,
                    base.as_ref().map(|model| &model.capabilities),
                    reasoning_model_ids.contains(&api.id),
                );

                let cost = base.as_ref().map(|m| m.cost.clone()).unwrap_or(ModelCost {
                    input: 0.0,
                    output: 0.0,
                    cache: ModelCostCache { read: 0.0, write: 0.0 },
                    experimental_over_200k: None,
                });

                let model = Model {
                    id: model_id.to_string(),
                    provider_id: provider_id.to_string(),
                    api,
                    name,
                    family,
                    capabilities: cap,
                    cost,
                    limit,
                    status,
                    options: options_model,
                    headers,
                    release_date,
                    variants: base
                        .filter(|_| connections.contains_key(provider_id))
                        .map(|model| model.variants)
                        .unwrap_or_default(),
                };
                models.insert(model_id.to_string(), model);
            }
        }

        for (id, model) in models.iter_mut() {
            let configured =
                provider.get("models").and_then(Value::as_object).and_then(|models| models.get(id));
            model_state::apply_api_overrides(&mut model.api, provider, configured);
        }

        database.insert(
            provider_id.to_string(),
            Info {
                id: provider_id.to_string(),
                name,
                source: ProviderSource::Config,
                env: env_arr,
                key: None,
                options,
                models,
            },
        );
    }

    if let Some(variables) = catalog_env {
        for provider in database.values_mut() {
            provider.env.retain(|name| {
                !variables.contains(name)
                    && !matches!(
                        name.as_str(),
                        "AWS_REGION" | "AWS_DEFAULT_REGION" | "AWS_PROFILE"
                            | "AWS_ACCESS_KEY_ID" | "AWS_SECRET_ACCESS_KEY" | "AWS_SESSION_TOKEN"
                            | "AWS_BEARER_TOKEN_BEDROCK" | "GOOGLE_APPLICATION_CREDENTIALS"
                    )
            });
        }
    }

    let env_vars = match accounts {
        AmbientAccounts::Excluded => HashMap::new(),
        AmbientAccounts::Read | AmbientAccounts::Discover => {
            let env_vars = env::all();
            for provider in
                database.values_mut().filter(|provider| !connections.contains_key(&provider.id))
            {
                let key = provider
                    .env
                    .iter()
                    .filter_map(|k| env_vars.get(k).cloned())
                    .find(|v| !v.is_empty());
                if let Some(k) = key {
                    provider.source = ProviderSource::Env;
                    if provider.env.len() == 1 {
                        provider.key = Some(k);
                    }
                }
            }

            for (provider_id, auth::Info::Api(api)) in auth::all() {
                if connections.contains_key(&provider_id) {
                    continue;
                }
                if let Some(p) = database.get_mut(&provider_id) {
                    p.source = ProviderSource::Api;
                    if p.key.as_deref().unwrap_or_default().trim().is_empty() {
                        p.key = Some(api.key);
                    }
                }
            }

            env_vars
        }
    };
    #[cfg(target_arch = "wasm32")]
    let _ = env_vars;

    #[cfg(not(target_arch = "wasm32"))]
    for (provider_id, provider) in database.iter_mut().filter(|(id, _)| {
        matches!(accounts, AmbientAccounts::Discover) && !connections.contains_key(*id)
    }) {
        let configured = config_providers
            .iter()
            .find(|(configured_id, _)| configured_id == provider_id)
            .map(|(_, value)| value);
        if configured.is_some_and(|value| value.get("model_catalog").is_some()) {
            continue;
        }
        let configured_api = configured
            .and_then(|value| value.get("api"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let configured_models =
            configured.and_then(|value| value.get("models")).and_then(Value::as_object);
        let bearer =
            provider.key.as_deref().filter(|key| is_real_bearer(key)).map(str::to_string).or_else(
                || {
                    provider
                        .env
                        .iter()
                        .filter_map(|name| env_vars.get(name))
                        .find(|key| is_real_bearer(key))
                        .cloned()
                },
            );
        let Some(bearer) = bearer else {
            continue;
        };

        if let Err(error) = discover_and_merge_provider(
            provider,
            configured_api.as_deref(),
            configured_models,
            &bearer,
        )
        .await
        {
            if refresh && provider_id == "shiju" {
                return Err(CatalogError::ShijuDiscovery(error.category()));
            }
            LOGGER.debug(
                "remote_model_discovery_failed",
                Some({
                    let mut fields = Map::new();
                    fields.insert("providerID".to_string(), Value::String(provider_id.clone()));
                    fields.insert(
                        "category".to_string(),
                        Value::String(error.category().to_string()),
                    );
                    fields
                }),
            );
        }
    }

    for (provider_id, provider) in database.into_iter() {
        let mut provider = provider;

        if apply_enabled_filter {
            provider.models.retain(|_, m| m.status == "active");
        }

        if apply_enabled_filter && provider.models.is_empty() {
            continue;
        }

        providers.insert(provider_id, provider);
    }

    Ok(State { providers })
}

pub fn init() {
    let _ = instance_state();
}

pub fn resolve_native_search_capabilities(
    model: &Capabilities,
    adapter: &str,
    request_path: &str,
) -> model_types::ProviderCapabilities {
    model_types::ProviderCapabilities {
        native_tool_calling: model.toolcall,
        native_tool_search: model.toolcall
            && model.native_tool_search
            && matches!(adapter.trim(), "openai" | "openai-compatible" | "openai-responses")
            && request_path == "responses",
        vision: model.input.image,
    }
}

pub struct Host {
    pub current_tenant_scope: fn() -> vw_api_transport::id::TenantScope,
    pub read_catalogs: fn(
        config::Config,
    ) -> agent_project::BoxFuture<
        Result<model_catalog::DeploymentCatalogs, config::Error>,
    >,
}
type RenewConnectionGrant =
    fn(config::Config, model_catalog::ConnectionCatalogKey)
        -> agent_project::BoxFuture<Result<(), config::Error>>;
type InstalledHost = (Host, Option<ReadConnections>, Option<RenewConnectionGrant>);
static HOST: std::sync::OnceLock<InstalledHost> = std::sync::OnceLock::new();

pub fn install_host(host: Host) {
    let _ = HOST.get_or_init(|| (host, None, None));
}

pub fn install_host_with_connections(
    host: Host,
    read_connections: ReadConnections,
    renew_connection_grant: RenewConnectionGrant,
) {
    let _ = HOST.get_or_init(|| (host, Some(read_connections), Some(renew_connection_grant)));
}

fn host() -> &'static Host {
    &installed_host().0
}

fn installed_host() -> &'static InstalledHost {
    HOST.get().expect("provider host must be installed before catalog access")
}

#[cfg(test)]
#[path = "provider_local_tests.rs"]
mod provider_local_tests;

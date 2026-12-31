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
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Weak};
use std::time::{Duration, Instant};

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

const CONNECTION_GRANT_TTL: Duration = Duration::from_secs(300);
const CONNECTION_RETRY_DELAY: Duration = Duration::from_secs(15);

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

pub struct CatalogSnapshot {
    config_version: Option<config::ConfigCacheVersion>,
    config: Arc<config::Config>,
    shiju_auth_key: Option<String>,
    has_shiju_connection: bool,
    connection_catalog_revision: u64,
    connections_expire_at: Option<Instant>,
    has_pending_connections: bool,
    always_check_connections: bool,
    catalog_revisions: Vec<(String, String)>,
    models_dev: Weak<HashMap<String, provider_model_cache::Provider>>,
    filtered: Arc<State>,
    settings: Arc<State>,
    defaults: Arc<HashMap<String, String>>,
    configured_default: Option<String>,
    connection_versions: Arc<model_catalog::ConnectionCatalogVersions>,
}

impl CatalogSnapshot {
    fn current_connection(&self, provider_id: &str) -> Option<&str> {
        Some(self.connection_versions.get(provider_id)?.as_ref()?.key.connection_id.as_str())
    }

    pub fn filtered_providers(&self) -> &HashMap<String, Info> {
        &self.filtered.providers
    }

    pub fn settings_providers(&self) -> &HashMap<String, Info> {
        &self.settings.providers
    }

    pub fn defaults(&self) -> &HashMap<String, String> {
        &self.defaults
    }

    pub fn configured_default(&self) -> Option<&str> {
        self.configured_default.as_deref()
    }

    pub fn get_filtered_provider(&self, provider_id: &str) -> Option<&Info> {
        self.filtered.providers.get(provider_id)
    }

    pub fn get_settings_provider(&self, provider_id: &str) -> Option<&Info> {
        self.settings.providers.get(provider_id)
    }

    pub fn get_model(&self, provider_id: &str, model_id: &str) -> Result<Model, CatalogError> {
        find_model_for_selection(self, provider_id, model_id)
    }

    pub fn check_execution_provider(&self, provider_id: &str) -> Result<(), CatalogError> {
        if let Some(Some(version)) = self.connection_versions.get(provider_id)
            && let Some(status) = version.discovery_status
        {
            return Err(CatalogError::ConnectionDiscoveryFailed {
                provider_id: provider_id.into(),
                status,
            });
        }
        Ok(())
    }

    fn matches_models_dev(
        &self,
        current: &Arc<HashMap<String, provider_model_cache::Provider>>,
    ) -> bool {
        self.models_dev.strong_count() > 0 && self.models_dev.as_ptr() == Arc::as_ptr(current)
    }
}

#[derive(Default)]
struct CatalogSlots {
    discover: Option<Arc<CatalogSnapshot>>,
    excluded: Option<Arc<CatalogSnapshot>>,
}

struct CatalogCell {
    slots: std::sync::RwLock<CatalogSlots>,
    refresh_lock: tokio::sync::Mutex<()>,
    generation: AtomicU64,
}

impl CatalogCell {
    fn new() -> Self {
        Self {
            slots: std::sync::RwLock::new(CatalogSlots::default()),
            refresh_lock: tokio::sync::Mutex::new(()),
            generation: AtomicU64::new(0),
        }
    }

    fn read_slot(&self, accounts: AmbientAccounts) -> Option<Arc<CatalogSnapshot>> {
        let guard = self.slots.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        match accounts {
            AmbientAccounts::Excluded => guard.excluded.clone(),
            AmbientAccounts::Read | AmbientAccounts::Discover => guard.discover.clone(),
        }
    }

    fn write_slot(
        &self,
        accounts: AmbientAccounts,
        generation: u64,
        snapshot: Arc<CatalogSnapshot>,
    ) {
        let mut guard = self.slots.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.generation.load(Ordering::Acquire) != generation {
            return;
        }
        match accounts {
            AmbientAccounts::Discover => guard.discover = Some(snapshot),
            AmbientAccounts::Excluded => guard.excluded = Some(snapshot),
            AmbientAccounts::Read => {}
        }
    }

    fn clear(&self) {
        let mut guard = self.slots.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.generation.fetch_add(1, Ordering::AcqRel);
        guard.discover = None;
        guard.excluded = None;
    }
}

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
pub fn with_config_read_failures<T>(failures: &[std::io::ErrorKind], run: impl FnOnce() -> T) -> T {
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

#[cfg(any(test, feature = "test-support"))]
fn has_pending_config_read_hooks() -> bool {
    let has_failures = CONFIG_READ_FAILURES.with(|faults| !faults.borrow().is_empty());
    has_failures || CONFIG_READ_BOUNDARY.try_with(|_| ()).is_ok()
}

fn current_provider_config_version() -> Option<config::ConfigCacheVersion> {
    let directory = instance::directory();
    let project_root = (!directory.is_empty()).then(|| std::path::Path::new(directory.as_str()));
    config::current_config_cache_version(project_root, true)
}

async fn provider_config_arc_with_version()
-> Result<(Arc<config::Config>, Option<config::ConfigCacheVersion>), config::Error> {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(kind) = CONFIG_READ_FAILURES.with(|faults| faults.borrow_mut().pop_front()) {
        return Err(config::Error::Io(std::io::Error::new(kind, "isolated catalog storage read")));
    }
    let tenant = (host().current_tenant_scope)();
    let directory = instance::directory();
    let result = if directory.is_empty() {
        config::get_global_for_tenant_arc_with_version(&tenant).await
    } else {
        config::get_project_for_tenant_arc_with_version(&tenant, std::path::Path::new(&directory))
            .await
    };
    #[cfg(any(test, feature = "test-support"))]
    if let Ok(boundary) = CONFIG_READ_BOUNDARY.try_with(Arc::clone) {
        boundary().await;
    }
    result
}

async fn provider_config() -> Result<config::Config, config::Error> {
    provider_config_arc_with_version().await.map(|(config, _)| (*config).clone())
}

fn instance_state()
-> impl Fn() -> agent_project::BoxFuture<Arc<CatalogCell>> + Send + Sync + 'static {
    agent_project::state::create(
        provider_scope_key,
        "provider_catalog",
        || async { CatalogCell::new() },
        None::<fn(Arc<CatalogCell>) -> agent_project::BoxFuture<()>>,
    )
}

fn shiju_auth_key() -> Option<String> {
    auth::get("shiju").map(|info| match info {
        auth::Info::Api(api) => api.key,
    })
}

fn config_has_model_catalog(config: &config::Config) -> bool {
    config.providers.values().any(|provider| provider.get("model_catalog").is_some())
}

async fn read_deployment_catalogs(
    config: &config::Config,
) -> Result<model_catalog::DeploymentCatalogs, config::Error> {
    if !config_has_model_catalog(config) {
        return Ok(model_catalog::DeploymentCatalogs::new());
    }
    (host().read_catalogs)(config.clone()).await
}

fn connections_has_selected(connections: &model_catalog::ConnectionCatalogs) -> bool {
    connections
        .values()
        .any(|catalog| matches!(catalog, model_catalog::ConnectionCatalog::Selected { .. }))
}

fn connections_need_discovery(connections: &model_catalog::ConnectionCatalogs) -> bool {
    connections.values().any(|catalog| match catalog {
        model_catalog::ConnectionCatalog::Unavailable => false,
        model_catalog::ConnectionCatalog::Selected { key, snapshot, .. } => {
            if snapshot.models.is_some() && snapshot.is_pending() {
                return false;
            }
            if key.method_id == "azure-entra" {
                return true;
            }
            snapshot.is_pending()
                || !snapshot.is_fresh(CONNECTION_GRANT_TTL, CONNECTION_RETRY_DELAY)
        }
    })
}

fn summarize_connection_freshness(
    connections: &model_catalog::ConnectionCatalogs,
) -> (Option<Instant>, bool, bool) {
    let mut expire_at: Option<Instant> = None;
    let mut has_pending = false;
    let mut always_check = false;
    for catalog in connections.values() {
        let model_catalog::ConnectionCatalog::Selected { key, snapshot, .. } = catalog else {
            continue;
        };
        if matches!(key.method_id.as_str(), "azure-entra" | "environment-key") {
            always_check = true;
        }
        if snapshot.is_pending() {
            if snapshot.models.is_none() {
                has_pending = true;
            }
            continue;
        }
        if let Some(checked_at) = snapshot.checked_at() {
            let ttl = if snapshot.models.is_some() {
                CONNECTION_GRANT_TTL
            } else {
                CONNECTION_RETRY_DELAY
            };
            let deadline = checked_at + ttl;
            expire_at = Some(match expire_at {
                Some(current) => current.min(deadline),
                None => deadline,
            });
        }
    }
    (expire_at, has_pending, always_check)
}

async fn try_fast_cached_snapshot(
    cell: &CatalogCell,
    accounts: AmbientAccounts,
) -> Option<Arc<CatalogSnapshot>> {
    #[cfg(any(test, feature = "test-support"))]
    if has_pending_config_read_hooks() {
        return None;
    }

    let cached = cell.read_slot(accounts)?;
    let cached_version = cached.config_version.as_ref()?;
    let current_version = current_provider_config_version()?;
    if &current_version != cached_version {
        return None;
    }
    if cached.always_check_connections {
        return None;
    }
    if !matches!(accounts, AmbientAccounts::Read) && cached.has_pending_connections {
        return None;
    }
    if cached.connections_expire_at.is_some_and(|deadline| Instant::now() >= deadline) {
        return None;
    }
    if model_catalog::connection_catalog_revision() != cached.connection_catalog_revision {
        return None;
    }
    let share_runtime_cache = !matches!(accounts, AmbientAccounts::Excluded);
    if share_runtime_cache && !cached.has_shiju_connection {
        if shiju_auth_key().as_deref() != cached.shiju_auth_key.as_deref() {
            return None;
        }
    }
    let models_dev = super::models::providers_arc().await;
    if !cached.matches_models_dev(&models_dev) {
        return None;
    }
    Some(cached)
}

async fn catalog_state_with_discovery(
    refresh: bool,
    accounts: AmbientAccounts,
) -> Result<Arc<CatalogSnapshot>, CatalogError> {
    let discover_accounts = !matches!(accounts, AmbientAccounts::Read);
    let share_runtime_cache = !matches!(accounts, AmbientAccounts::Excluded);
    let cell = instance_state()().await;

    if !refresh && let Some(snapshot) = try_fast_cached_snapshot(&cell, accounts).await {
        return Ok(snapshot);
    }

    let mut refresh_guard = cell.refresh_lock.lock().await;
    if !refresh && let Some(snapshot) = try_fast_cached_snapshot(&cell, accounts).await {
        return Ok(snapshot);
    }

    let generation = cell.generation.load(Ordering::Acquire);
    let (mut config, mut config_version) = provider_config_arc_with_version().await?;
    let mut catalogs = read_deployment_catalogs(&config).await?;
    let mut connection_catalog_revision = model_catalog::connection_catalog_revision();
    let mut connections = read_connections(&config, false, false).await?;
    let mut connection_versions = connection_versions_for(&connections);

    if discover_accounts
        && (connections_need_discovery(&connections)
            || (refresh && connections_has_selected(&connections)))
    {
        let mut force = refresh;
        loop {
            drop(refresh_guard);
            let discovered = read_connections(&config, true, force).await?;
            refresh_guard = cell.refresh_lock.lock().await;
            let (latest_config, latest_version) = provider_config_arc_with_version().await?;
            let config_changed = !Arc::ptr_eq(&latest_config, &config)
                && (latest_config.providers != config.providers
                    || latest_config.default_model != config.default_model);
            if config_changed || !Arc::ptr_eq(&latest_config, &config) {
                config = latest_config;
                config_version = latest_version;
            }
            catalogs = read_deployment_catalogs(&config).await?;
            connection_catalog_revision = model_catalog::connection_catalog_revision();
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

    let has_shiju_connection = connections.contains_key("shiju");
    let current_shiju_auth =
        if share_runtime_cache && !has_shiju_connection { shiju_auth_key() } else { None };
    let catalog_revisions: Vec<(String, String)> = model_catalog::revisions(&catalogs)
        .map(|(id, revision)| (id.to_owned(), revision.to_owned()))
        .collect();
    let (connections_expire_at, has_pending_connections, always_check_connections) =
        summarize_connection_freshness(&connections);

    super::models::init();
    let models_dev = super::models::providers_arc().await;

    if !refresh
        && let Some(cached) = cell.read_slot(accounts)
        && cached.matches_models_dev(&models_dev)
        && cached.has_shiju_connection == has_shiju_connection
        && cached.shiju_auth_key == current_shiju_auth
        && cached.catalog_revisions == catalog_revisions
        && *cached.connection_versions == connection_versions
        && (Arc::ptr_eq(&cached.config, &config)
            || (cached.config.providers == config.providers
                && cached.config.default_model == config.default_model))
    {
        if cached.config_version != config_version
            || cached.connection_catalog_revision != connection_catalog_revision
        {
            let refreshed_meta = Arc::new(CatalogSnapshot {
                config_version,
                config,
                shiju_auth_key: current_shiju_auth,
                has_shiju_connection,
                connection_catalog_revision,
                connections_expire_at,
                has_pending_connections,
                always_check_connections,
                catalog_revisions,
                models_dev: Arc::downgrade(&models_dev),
                filtered: Arc::clone(&cached.filtered),
                settings: Arc::clone(&cached.settings),
                defaults: Arc::clone(&cached.defaults),
                configured_default: cached.configured_default.clone(),
                connection_versions: Arc::clone(&cached.connection_versions),
            });
            cell.write_slot(accounts, generation, Arc::clone(&refreshed_meta));
            return Ok(refreshed_meta);
        }
        return Ok(cached);
    }

    let configured_default = config.default_model.clone();
    let configured = load_provider_overrides(&config);
    let mut settings = build_state_from_config_with_models(
        &configured,
        false,
        refresh,
        accounts,
        &connections,
        &models_dev,
    )
    .await?;
    let mut defaults = model_catalog::project_runtime(&mut settings, &catalogs);
    let mut runtime = runtime_baseline(&settings, &connections);
    model_catalog::project_aliases(&mut settings, &catalogs);
    model_catalog::project_connections(&mut runtime, &mut settings, &connections, &configured);
    runtime.providers.retain(|_, provider| {
        provider.models.retain(|_, model| model.status == "active");
        !provider.models.is_empty()
    });
    defaults.retain(|provider, model| {
        runtime.providers.get(provider).is_some_and(|provider| provider.models.contains_key(model))
    });
    let snapshot = Arc::new(CatalogSnapshot {
        config_version,
        config,
        shiju_auth_key: current_shiju_auth,
        has_shiju_connection,
        connection_catalog_revision,
        connections_expire_at,
        has_pending_connections,
        always_check_connections,
        catalog_revisions,
        models_dev: Arc::downgrade(&models_dev),
        filtered: Arc::new(runtime),
        settings: Arc::new(settings),
        defaults: Arc::new(defaults),
        configured_default,
        connection_versions: Arc::new(connection_versions),
    });
    cell.write_slot(accounts, generation, Arc::clone(&snapshot));
    Ok(snapshot)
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
        let models: HashMap<_, _> = provider
            .models
            .iter()
            .filter(|(_, model)| model.status == "active")
            .map(|(id, model)| (id.clone(), model.clone()))
            .collect();
        if !models.is_empty() {
            runtime.providers.insert(
                id.clone(),
                Info {
                    id: provider.id.clone(),
                    name: provider.name.clone(),
                    source: provider.source.clone(),
                    env: provider.env.clone(),
                    key: provider.key.clone(),
                    options: provider.options.clone(),
                    models,
                },
            );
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

pub async fn catalog_snapshot() -> Result<Arc<CatalogSnapshot>, CatalogError> {
    catalog_state(false).await
}

pub async fn resolve_model_for_execution(
    provider_id: &str,
    model_id: &str,
) -> Result<(Info, Model), CatalogError> {
    let snapshot = catalog_state(false).await?;
    snapshot.check_execution_provider(provider_id)?;
    let model = find_model_for_selection(&snapshot, provider_id, model_id)?;
    let provider = snapshot.filtered.providers.get(provider_id).cloned().ok_or_else(|| {
        ModelNotFoundError {
            provider_id: provider_id.to_string(),
            model_id: model_id.to_string(),
            suggestions: Vec::new(),
        }
    })?;
    Ok((provider, model))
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
    if let Some(provider_id) = requested_provider {
        snapshot.check_execution_provider(provider_id)?;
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
    Ok((snapshot.settings.providers.clone(), (*snapshot.defaults).clone()))
}

pub async fn settings_provider_list_for_local_gateway(
    refresh: bool,
) -> Result<(HashMap<String, Info>, HashMap<String, String>), CatalogError> {
    let snapshot = catalog_state(refresh).await?;
    Ok((snapshot.settings.providers.clone(), (*snapshot.defaults).clone()))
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
    let default_model = catalog_default_model(&snapshot)
        .ok()
        .map(|model| format!("{}/{}", model.provider_id, model.model_id));
    Ok((snapshot.settings.providers.clone(), (*snapshot.defaults).clone(), default_model))
}

pub async fn invalidate_cache() {
    instance_state()().await.clear();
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
        && version
            .key
            .endpoint_revision
            .as_ref()
            .is_none_or(|(url, adapter)| url != &api.url || adapter != &api.adapter)
    {
        return Ok(provider.cloned());
    }
    let Some(renew) = installed_host().2 else {
        return Ok(provider.cloned());
    };
    renew(provider_config().await?, version.key.clone()).await?;
    let current = catalog_state_with_discovery(false, AmbientAccounts::Read).await?;
    if current
        .connection_versions
        .get(provider_id)
        .and_then(Option::as_ref)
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
            && !matches!(
                model.api.adapter.trim(),
                "acp" | "agent-client-protocol" | "agent_client_protocol"
            )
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
    providers
        .into_iter()
        .find_map(|provider| {
            if let Some(model) =
                snapshot.defaults.get(&provider.id).and_then(|id| provider.models.get(id))
                && eligible(model)
            {
                return Some(reference(model));
            }
            sort(provider.models.values().filter(|model| eligible(model)).cloned().collect())
                .first()
                .map(reference)
        })
        .ok_or_else(|| "没有可用的模型".into())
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

fn load_provider_overrides(config: &config::Config) -> Vec<(String, Value)> {
    config
        .providers
        .iter()
        .filter_map(|(provider_id, provider_cfg)| {
            provider_cfg.as_object().map(|obj| (provider_id.clone(), Value::Object(obj.clone())))
        })
        .collect()
}

fn from_models_dev_provider_disabled(provider: &provider_model_cache::Provider) -> Info {
    let mut models = HashMap::with_capacity(provider.models.len());
    for model in provider.models.values() {
        let mut converted = from_models_dev_model(provider, model);
        converted.status = "disabled".to_string();
        models.insert(model.id.clone(), converted);
    }

    Info {
        id: provider.id.clone(),
        source: ProviderSource::Custom,
        name: provider.name.clone(),
        env: provider.env.clone(),
        key: None,
        options: HashMap::new(),
        models,
    }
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
    let config = provider_config().await.expect("test configuration");
    let configured = load_provider_overrides(&config);
    super::models::init();
    let models_dev = super::models::providers_arc().await;
    build_state_from_config_with_models(
        &configured,
        apply_enabled_filter,
        false,
        AmbientAccounts::Discover,
        &model_catalog::ConnectionCatalogs::new(),
        &models_dev,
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

async fn build_state_from_config_with_models(
    config_providers: &[(String, Value)],
    apply_enabled_filter: bool,
    refresh: bool,
    accounts: AmbientAccounts,
    connections: &model_catalog::ConnectionCatalogs,
    models_dev: &HashMap<String, provider_model_cache::Provider>,
) -> Result<State, CatalogError> {
    #[cfg(target_arch = "wasm32")]
    let _ = refresh;
    let gateway_connections = HOST.get().is_some_and(|host| host.1.is_some());
    let catalog_env = gateway_connections.then(|| {
        static BUNDLED: LazyLock<HashSet<String>> = LazyLock::new(|| {
            provider_model_cache::bundled_models_arc()
                .values()
                .flat_map(|provider| provider.env.iter().cloned())
                .collect()
        });
        let mut variables = (*BUNDLED).clone();
        variables.extend(models_dev.values().flat_map(|provider| provider.env.iter().cloned()));
        variables
    });
    let enriched = model_catalog::connection_enriched_providers(models_dev, connections);

    let mut database = HashMap::with_capacity(models_dev.len() + enriched.len());
    for (k, v) in models_dev {
        if !enriched.contains_key(k) {
            database.insert(k.clone(), from_models_dev_provider_disabled(v));
        }
    }
    for (k, v) in &enriched {
        database.insert(k.clone(), from_models_dev_provider_disabled(v));
    }

    let mut reasoning_model_ids: Option<HashSet<&str>> = None;

    let mut providers: HashMap<String, Info> = HashMap::new();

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

                let catalog_reasoning = if base.is_none() {
                    let ids = reasoning_model_ids.get_or_insert_with(|| {
                        models_dev
                            .iter()
                            .filter(|(id, _)| !enriched.contains_key(*id))
                            .map(|(_, provider)| provider)
                            .chain(enriched.values())
                            .flat_map(|provider| provider.models.values())
                            .filter(|model| model.reasoning.unwrap_or(false))
                            .map(|model| model.id.as_str())
                            .filter(|id| !id.is_empty())
                            .collect()
                    });
                    ids.contains(api.id.as_str())
                } else {
                    false
                };
                let cap = resolve_model_capabilities(
                    model_cfg,
                    base.as_ref().map(|model| &model.capabilities),
                    catalog_reasoning,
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
                        "AWS_REGION"
                            | "AWS_DEFAULT_REGION"
                            | "AWS_PROFILE"
                            | "AWS_ACCESS_KEY_ID"
                            | "AWS_SECRET_ACCESS_KEY"
                            | "AWS_SESSION_TOKEN"
                            | "AWS_BEARER_TOKEN_BEDROCK"
                            | "GOOGLE_APPLICATION_CREDENTIALS"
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
    if matches!(accounts, AmbientAccounts::Discover) {
        let candidate_ids: Vec<String> =
            database.keys().filter(|id| !connections.contains_key(*id)).cloned().collect();
        let mut discovery_targets = Vec::new();
        for provider_id in candidate_ids {
            let configured = config_providers
                .iter()
                .find(|(configured_id, _)| configured_id == &provider_id)
                .map(|(_, value)| value);
            if configured.is_some_and(|value| value.get("model_catalog").is_some()) {
                continue;
            }
            let Some(provider) = database.get(&provider_id) else {
                continue;
            };
            let bearer = provider
                .key
                .as_deref()
                .filter(|key| is_real_bearer(key))
                .map(str::to_string)
                .or_else(|| {
                    provider
                        .env
                        .iter()
                        .filter_map(|name| env_vars.get(name))
                        .find(|key| is_real_bearer(key))
                        .cloned()
                });
            let Some(bearer) = bearer else {
                continue;
            };
            let configured_api = configured
                .and_then(|value| value.get("api"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let configured_models =
                configured.and_then(|value| value.get("models")).and_then(Value::as_object);
            if let Some(provider) = database.remove(&provider_id) {
                discovery_targets.push((
                    provider_id,
                    provider,
                    configured_api,
                    configured_models,
                    bearer,
                ));
            }
        }

        let discovered = futures_util::future::join_all(discovery_targets.into_iter().map(
            |(provider_id, mut provider, configured_api, configured_models, bearer)| async move {
                let result = discover_and_merge_provider(
                    &mut provider,
                    configured_api.as_deref(),
                    configured_models,
                    &bearer,
                )
                .await;
                (provider_id, provider, result)
            },
        ))
        .await;

        for (provider_id, provider, result) in discovered {
            if let Err(error) = result {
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
            database.insert(provider_id, provider);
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
type RenewConnectionGrant = fn(
    config::Config,
    model_catalog::ConnectionCatalogKey,
) -> agent_project::BoxFuture<Result<(), config::Error>>;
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

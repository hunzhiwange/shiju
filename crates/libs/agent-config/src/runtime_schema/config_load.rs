use anyhow::{Context, Result};
#[cfg(not(target_arch = "wasm32"))]
use std::collections::{HashMap, HashSet};
#[cfg(not(target_arch = "wasm32"))]
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{LazyLock, Mutex, RwLock};
#[cfg(not(target_arch = "wasm32"))]
use tokio::fs;

use config_aggregate::Config;
use vw_api_transport::id::TenantScope;

use crate::runtime_schema::config_env::apply_env_overrides;
#[cfg(not(target_arch = "wasm32"))]
use crate::runtime_schema::config_helpers::config_dir_creation_error;
#[cfg(target_arch = "wasm32")]
use crate::runtime_schema::config_validate::validate_config;
#[cfg(not(target_arch = "wasm32"))]
use crate::runtime_schema::{default_config_and_workspace_dirs, resolve_runtime_config_dirs};
use crate::schema::workspace::ConfigResolutionSource;
#[cfg(not(target_arch = "wasm32"))]
use crate::schema::workspace::resolve_runtime_config_dirs_sync;
#[cfg(not(target_arch = "wasm32"))]
use crate::store::{
    SqliteCacheStamp, SystemConfigStore, sqlite_cache_stamp, sqlite_cache_stamp_if_warm,
};
#[cfg(not(target_arch = "wasm32"))]
use agent_database::GlobalDatabase;
#[cfg(not(target_arch = "wasm32"))]
use secret_store::gateway_skey_store::GatewaySkeyStore;

pub use crate::schema::config_load::{config_json_path, is_retired_agent_tool_policy};

#[cfg(not(target_arch = "wasm32"))]
const CONFIG_CACHE_CAPACITY: usize = 64;
#[cfg(not(target_arch = "wasm32"))]
const CREATED_DIRS_CACHE_CAPACITY: usize = 256;

#[cfg(not(target_arch = "wasm32"))]
const CONFIG_OVERRIDE_ENV_KEYS: &[&str] = &[
    "VIBEWINDOW_API_KEY",
    "API_KEY",
    "VIBEWINDOW_PROVIDER",
    "VIBEWINDOW_MODEL_PROVIDER",
    "MODEL_PROVIDER",
    "PROVIDER",
    "VIBEWINDOW_MODEL",
    "MODEL",
    "OPENAI_API_KEY",
    "VIBEWINDOW_WORKSPACE",
    "VIBEWINDOW_SKILLS_PROMPT_MODE",
    "VIBEWINDOW_GATEWAY_PORT",
    "PORT",
    "VIBEWINDOW_GATEWAY_HOST",
    "HOST",
    "VIBEWINDOW_ALLOW_PUBLIC_BIND",
    "VIBEWINDOW_TEMPERATURE",
    "VIBEWINDOW_MODEL_SUPPORT_VISION",
    "MODEL_SUPPORT_VISION",
    "VIBEWINDOW_WEB_SEARCH_ENABLED",
    "WEB_SEARCH_ENABLED",
    "VIBEWINDOW_WEB_SEARCH_PROVIDER",
    "WEB_SEARCH_PROVIDER",
    "VIBEWINDOW_BRAVE_API_KEY",
    "BRAVE_API_KEY",
    "VIBEWINDOW_WEB_SEARCH_MAX_RESULTS",
    "WEB_SEARCH_MAX_RESULTS",
    "VIBEWINDOW_WEB_SEARCH_TIMEOUT_SECS",
    "WEB_SEARCH_TIMEOUT_SECS",
    "VIBEWINDOW_PROXY_ENABLED",
    "VIBEWINDOW_HTTP_PROXY",
    "HTTP_PROXY",
    "VIBEWINDOW_HTTPS_PROXY",
    "HTTPS_PROXY",
    "VIBEWINDOW_ALL_PROXY",
    "ALL_PROXY",
    "VIBEWINDOW_NO_PROXY",
    "NO_PROXY",
    "VIBEWINDOW_PROXY_SCOPE",
    "VIBEWINDOW_PROXY_SERVICES",
];

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigCacheVersion {
    db_path: PathBuf,
    stamp: SqliteCacheStamp,
    config_dir: PathBuf,
    workspace_dir: PathBuf,
    env_fingerprint: u64,
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigCacheVersion {
    revision: u64,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct CachedConfigKey {
    db_path: PathBuf,
    platform_id: String,
    company_id: String,
    project_root: Option<PathBuf>,
    config_dir: PathBuf,
    workspace_dir: PathBuf,
    include_env: bool,
    include_gateway_skeys: bool,
    env_fingerprint: u64,
}

#[cfg(not(target_arch = "wasm32"))]
struct CachedConfigEntry {
    stamp: SqliteCacheStamp,
    config: Arc<Config>,
    last_used: AtomicU64,
}

#[cfg(not(target_arch = "wasm32"))]
static CONFIG_CACHE: LazyLock<RwLock<HashMap<CachedConfigKey, CachedConfigEntry>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));
#[cfg(not(target_arch = "wasm32"))]
static CONFIG_CACHE_TICK: AtomicU64 = AtomicU64::new(1);
#[cfg(not(target_arch = "wasm32"))]
static CREATED_DIRS: LazyLock<Mutex<HashSet<PathBuf>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

#[cfg(not(target_arch = "wasm32"))]
fn current_env_fingerprint() -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for &key in CONFIG_OVERRIDE_ENV_KEYS {
        key.hash(&mut hasher);
        std::env::var_os(key).hash(&mut hasher);
    }
    hasher.finish()
}

#[cfg(not(target_arch = "wasm32"))]
fn is_dir_cached(path: &Path) -> bool {
    CREATED_DIRS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).contains(path)
}

#[cfg(not(target_arch = "wasm32"))]
fn record_created_dir(path: &Path) {
    let mut guard = CREATED_DIRS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if guard.len() >= CREATED_DIRS_CACHE_CAPACITY {
        guard.retain(|candidate| candidate.is_dir());
    }
    guard.insert(path.to_path_buf());
}

#[cfg(not(target_arch = "wasm32"))]
fn ensure_dir_created_sync(path: &Path, context: impl FnOnce() -> String) -> Result<()> {
    if is_dir_cached(path) {
        return Ok(());
    }
    std::fs::create_dir_all(path).with_context(context)?;
    record_created_dir(path);
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
async fn ensure_dir_created_async(path: &Path, context: impl FnOnce() -> String) -> Result<()> {
    if is_dir_cached(path) {
        return Ok(());
    }
    fs::create_dir_all(path).await.with_context(context)?;
    record_created_dir(path);
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn resolved_config_home() -> Result<PathBuf> {
    let home = crate::runtime_home::config_home()?;
    #[cfg(any(test, feature = "test-support"))]
    let home = std::env::var_os("VW_MODEL_RECOVERY_TEST_ROOT").map(PathBuf::from).unwrap_or(home);
    Ok(home)
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_runtime_dirs_sync(
    project_root: Option<&Path>,
) -> Result<(PathBuf, PathBuf, PathBuf, ConfigResolutionSource)> {
    let home = resolved_config_home()?;
    let (default_config_dir, default_workspace_dir) = default_config_and_workspace_dirs()?;
    let (config_dir, resolved_workspace_dir, resolution_source) =
        resolve_runtime_config_dirs_sync(&default_config_dir, &default_workspace_dir)?;
    let workspace_dir = project_root.map(Path::to_path_buf).unwrap_or(resolved_workspace_dir);
    Ok((home, config_dir, workspace_dir, resolution_source))
}

#[cfg(not(target_arch = "wasm32"))]
fn cache_lookup(key: &CachedConfigKey, stamp: SqliteCacheStamp) -> Option<Arc<Config>> {
    let guard = CONFIG_CACHE.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    let entry = guard.get(key)?;
    if entry.stamp != stamp {
        return None;
    }
    entry.last_used.store(CONFIG_CACHE_TICK.fetch_add(1, Ordering::Relaxed), Ordering::Relaxed);
    Some(Arc::clone(&entry.config))
}

#[cfg(not(target_arch = "wasm32"))]
fn cache_insert(key: CachedConfigKey, stamp: SqliteCacheStamp, config: Arc<Config>) {
    let mut guard = CONFIG_CACHE.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(existing) = guard.get(&key)
        && !SqliteCacheStamp::should_replace(existing.stamp, stamp)
    {
        return;
    }
    if !guard.contains_key(&key) && guard.len() >= CONFIG_CACHE_CAPACITY {
        if let Some(oldest) = guard
            .iter()
            .min_by_key(|(_, entry)| entry.last_used.load(Ordering::Relaxed))
            .map(|(k, _)| k.clone())
        {
            guard.remove(&oldest);
        }
    }
    let tick = CONFIG_CACHE_TICK.fetch_add(1, Ordering::Relaxed);
    guard.insert(key, CachedConfigEntry { stamp, config, last_used: AtomicU64::new(tick) });
}

#[cfg(not(target_arch = "wasm32"))]
pub fn current_config_cache_version(
    project_root: Option<&Path>,
    include_env: bool,
) -> Option<ConfigCacheVersion> {
    let (home, config_dir, workspace_dir, _) = resolve_runtime_dirs_sync(project_root).ok()?;
    if !is_dir_cached(&config_dir) {
        return None;
    }
    if project_root.is_none() && !is_dir_cached(&workspace_dir) {
        return None;
    }
    let database = GlobalDatabase::for_home(&home).ok()?;
    let (db_path, stamp) = sqlite_cache_stamp_if_warm(&database).ok()??;
    let env_fingerprint = if include_env { current_env_fingerprint() } else { 0 };
    Some(ConfigCacheVersion { db_path, stamp, config_dir, workspace_dir, env_fingerprint })
}

#[cfg(target_arch = "wasm32")]
pub fn current_config_cache_version(
    _project_root: Option<&Path>,
    _include_env: bool,
) -> Option<ConfigCacheVersion> {
    Some(ConfigCacheVersion { revision: crate::runtime::config_revision() })
}

#[cfg(not(target_arch = "wasm32"))]
fn try_fast_cache_hit(
    tenant: &TenantScope,
    project_root: Option<&Path>,
    include_env: bool,
    include_gateway_skeys: bool,
) -> Result<Option<(Arc<Config>, ConfigCacheVersion)>> {
    let (home, config_dir, workspace_dir, _) = resolve_runtime_dirs_sync(project_root)?;
    if !is_dir_cached(&config_dir) {
        return Ok(None);
    }
    if project_root.is_none() && !is_dir_cached(&workspace_dir) {
        return Ok(None);
    }
    let database = GlobalDatabase::for_home(&home)?;
    let Some((db_path, stamp)) = sqlite_cache_stamp_if_warm(&database)? else {
        return Ok(None);
    };
    let env_fingerprint = if include_env { current_env_fingerprint() } else { 0 };
    let key = CachedConfigKey {
        db_path: db_path.clone(),
        platform_id: tenant.platform_id().as_ref().to_owned(),
        company_id: tenant.company_id().as_ref().to_owned(),
        project_root: project_root.map(Path::to_path_buf),
        config_dir: config_dir.clone(),
        workspace_dir: workspace_dir.clone(),
        include_env,
        include_gateway_skeys,
        env_fingerprint,
    };
    Ok(cache_lookup(&key, stamp).map(|config| {
        (config, ConfigCacheVersion { db_path, stamp, config_dir, workspace_dir, env_fingerprint })
    }))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn load_cached_config_from_store_sync(
    store: &SystemConfigStore,
    tenant: &TenantScope,
    project_root: Option<&Path>,
    config_dir: &Path,
    workspace_dir: PathBuf,
    resolution_source: ConfigResolutionSource,
    include_env: bool,
    include_gateway_skeys: bool,
) -> Result<(Arc<Config>, Option<ConfigCacheVersion>)> {
    let env_fingerprint = if include_env { current_env_fingerprint() } else { 0 };
    let cache_meta = match store.sqlite_database() {
        Some(database) => sqlite_cache_stamp(database)?,
        None => None,
    };

    if let Some((ref db_path, stamp)) = cache_meta {
        let key = CachedConfigKey {
            db_path: db_path.clone(),
            platform_id: tenant.platform_id().as_ref().to_owned(),
            company_id: tenant.company_id().as_ref().to_owned(),
            project_root: project_root.map(Path::to_path_buf),
            config_dir: config_dir.to_path_buf(),
            workspace_dir: workspace_dir.clone(),
            include_env,
            include_gateway_skeys,
            env_fingerprint,
        };
        if let Some(cached) = cache_lookup(&key, stamp) {
            return Ok((
                cached,
                Some(ConfigCacheVersion {
                    db_path: db_path.clone(),
                    stamp,
                    config_dir: config_dir.to_path_buf(),
                    workspace_dir,
                    env_fingerprint,
                }),
            ));
        }

        let apply_env = |config: &mut Config| {
            if include_env {
                apply_env_overrides(config);
            }
        };
        let (mut config, initialized) =
            crate::schema::config_load::load_config_for_tenant_from_store_sync(
                store,
                tenant,
                project_root,
                config_dir,
                workspace_dir.clone(),
                resolution_source.as_str(),
                apply_env,
            )?;
        if include_gateway_skeys && let Some(database) = store.sqlite_database() {
            config.gateway.skeys = GatewaySkeyStore::new(database.clone())?.load(tenant)?;
        }
        let config = Arc::new(config);
        let version = if !initialized {
            cache_insert(key, stamp, Arc::clone(&config));
            Some(ConfigCacheVersion {
                db_path: db_path.clone(),
                stamp,
                config_dir: config_dir.to_path_buf(),
                workspace_dir,
                env_fingerprint,
            })
        } else {
            None
        };
        return Ok((config, version));
    }

    let apply_env = |config: &mut Config| {
        if include_env {
            apply_env_overrides(config);
        }
    };
    let (mut config, _) = crate::schema::config_load::load_config_for_tenant_from_store_sync(
        store,
        tenant,
        project_root,
        config_dir,
        workspace_dir,
        resolution_source.as_str(),
        apply_env,
    )?;
    if include_gateway_skeys {
        config.gateway.skeys = GatewaySkeyStore::new(store.database().clone())?.load(tenant)?;
    }
    Ok((Arc::new(config), None))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn load_or_init_config_arc_sync(
    tenant: &TenantScope,
    project_root: Option<&Path>,
    include_env: bool,
    include_gateway_skeys: bool,
) -> Result<(Arc<Config>, Option<ConfigCacheVersion>)> {
    let (home, config_dir, workspace_dir, resolution_source) =
        resolve_runtime_dirs_sync(project_root)?;
    ensure_dir_created_sync(&config_dir, || config_dir_creation_error(&config_dir))?;
    if project_root.is_none() {
        ensure_dir_created_sync(&workspace_dir, || {
            "Failed to create workspace directory".to_string()
        })?;
    }
    let database = GlobalDatabase::for_home(home)?;
    let store = SystemConfigStore::new(database)?;
    load_cached_config_from_store_sync(
        &store,
        tenant,
        project_root,
        &config_dir,
        workspace_dir,
        resolution_source,
        include_env,
        include_gateway_skeys,
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn load_or_init_config_arc_for_tenant(
    tenant: &TenantScope,
    project_root: Option<&Path>,
    include_env: bool,
    include_gateway_skeys: bool,
) -> Result<(Arc<Config>, Option<ConfigCacheVersion>)> {
    if let Some((config, version)) =
        try_fast_cache_hit(tenant, project_root, include_env, include_gateway_skeys)?
    {
        return Ok((config, Some(version)));
    }

    let tenant = tenant.clone();
    let project_root = project_root.map(Path::to_path_buf);
    let load = move || {
        load_or_init_config_arc_sync(
            &tenant,
            project_root.as_deref(),
            include_env,
            include_gateway_skeys,
        )
    };
    #[cfg(any(test, feature = "test-support"))]
    let load = agent_database::inherit_test_database_context(load);
    tokio::task::spawn_blocking(load).await.context("join system config load task")?
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn load_or_init_config_arc_for_tenant(
    _tenant: &TenantScope,
    _project_root: Option<&Path>,
    include_env: bool,
    _include_gateway_skeys: bool,
) -> Result<(Arc<Config>, Option<ConfigCacheVersion>)> {
    let mut config = Config::default();
    if include_env {
        apply_env_overrides(&mut config);
    }
    validate_config(&config)?;
    Ok((Arc::new(config), Some(ConfigCacheVersion { revision: crate::runtime::config_revision() })))
}

pub async fn load_config_from_toml_path(
    config_path: &Path,
    workspace_dir: PathBuf,
    config_dir: &Path,
    source: ConfigResolutionSource,
) -> Result<Config> {
    crate::schema::config_load::load_config_from_toml_path(
        config_path,
        workspace_dir,
        config_dir,
        source.as_str(),
        apply_env_overrides,
    )
    .await
}
pub async fn load_config_from_json_root(
    config_path: &Path,
    workspace_dir: PathBuf,
    config_dir: &Path,
    source: ConfigResolutionSource,
) -> Result<Option<Config>> {
    crate::schema::config_load::load_config_from_json_root(
        config_path,
        workspace_dir,
        config_dir,
        source.as_str(),
        apply_env_overrides,
    )
    .await
}
#[cfg(not(target_arch = "wasm32"))]
pub async fn load_config_for_tenant_from_store(
    store: &SystemConfigStore,
    tenant: &TenantScope,
    project_root: Option<&Path>,
    config_dir: &Path,
    workspace_dir: PathBuf,
    source: ConfigResolutionSource,
    apply_environment: impl Fn(&mut Config) + Send + 'static,
) -> Result<Config> {
    crate::schema::config_load::load_config_for_tenant_from_store(
        store,
        tenant,
        project_root,
        config_dir,
        workspace_dir,
        source.as_str(),
        apply_environment,
    )
    .await
}
#[cfg(not(target_arch = "wasm32"))]
impl crate::schema::config_load::ConfigLoadStore for SystemConfigStore {
    fn get(&self, tenant: &TenantScope) -> Result<Option<String>> {
        self.get(tenant)
    }
    fn get_project(&self, tenant: &TenantScope, project: &str) -> Result<Option<String>> {
        self.get_project(tenant, project)
    }
    fn initialize_if_absent(&self, tenant: &TenantScope, payload: &str) -> Result<bool> {
        self.compare_and_swap(tenant, None, payload, None)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct TenantConfigSource {
    pub store: SystemConfigStore,
    config_dir: PathBuf,
    workspace_dir: PathBuf,
    resolution_source: ConfigResolutionSource,
}

#[cfg(not(target_arch = "wasm32"))]
impl TenantConfigSource {
    pub async fn open(project_root: Option<&Path>) -> Result<Self> {
        let home = resolved_config_home()?;

        let open_store = move || SystemConfigStore::new(GlobalDatabase::for_home(home)?);
        #[cfg(any(test, feature = "test-support"))]
        let open_store = agent_database::inherit_test_database_context(open_store);
        let store = tokio::task::spawn_blocking(open_store)
            .await
            .context("join system config store initialization task")??;

        let (default_config_dir, default_workspace_dir) = default_config_and_workspace_dirs()?;
        let (config_dir, resolved_workspace_dir, resolution_source) =
            resolve_runtime_config_dirs(&default_config_dir, &default_workspace_dir).await?;
        ensure_dir_created_async(&config_dir, || config_dir_creation_error(&config_dir)).await?;

        let workspace_dir = project_root.map(Path::to_path_buf).unwrap_or(resolved_workspace_dir);
        if project_root.is_none() {
            ensure_dir_created_async(&workspace_dir, || {
                "Failed to create workspace directory".to_string()
            })
            .await?;
        }
        Ok(Self { store, config_dir, workspace_dir, resolution_source })
    }

    pub async fn read_for_patch(&self, tenant: &TenantScope) -> Result<(Config, Option<String>)> {
        crate::schema::config_load::read_for_patch(
            &self.store,
            tenant,
            &self.config_dir,
            &self.workspace_dir,
            apply_env_overrides,
        )
        .await
    }

    #[allow(dead_code)]
    pub(crate) fn resolution_source(&self) -> ConfigResolutionSource {
        self.resolution_source
    }
}

pub async fn load_or_init_config_for_tenant(
    tenant: &TenantScope,
    project_root: Option<&Path>,
) -> Result<Config> {
    let (config, _) = load_or_init_config_arc_for_tenant(tenant, project_root, true, false).await?;
    Ok((*config).clone())
}

pub async fn load_or_init_config_for_tenant_without_env(
    tenant: &TenantScope,
    project_root: Option<&Path>,
) -> Result<Config> {
    let (config, _) =
        load_or_init_config_arc_for_tenant(tenant, project_root, false, false).await?;
    Ok((*config).clone())
}

pub async fn load_or_init_config() -> Result<Config> {
    load_or_init_config_for_tenant(&TenantScope::default(), None).await
}

#[cfg(not(target_arch = "wasm32"))]
use agent_database::GlobalDatabase;
use agent_log as log;
#[cfg(not(target_arch = "wasm32"))]
use secret_store::gateway_skey_store::GatewaySkeyReplacement;
#[cfg(not(target_arch = "wasm32"))]
use secret_store::gateway_skey_store::GatewaySkeyStore;
use serde_json::{Map, Value};
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;
#[cfg(test)]
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::LazyLock;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::RwLock;
#[cfg(target_arch = "wasm32")]
use std::sync::atomic::{AtomicU64, Ordering};
use storage_types as storage;
use vw_api_transport::id::TenantScope;

use crate::runtime_schema as schema;
#[cfg(not(target_arch = "wasm32"))]
pub use crate::store::{SystemConfigStore, config_revision, subscribe_config_changes};
pub use schema::config_load::{ConfigCacheVersion, current_config_cache_version};
pub use schema::*;
#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "store_tests.rs"]
mod store_tests;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;
#[cfg(test)]
#[path = "traits_tests.rs"]
mod traits_tests;

#[cfg(not(target_arch = "wasm32"))]
#[cfg(test)]
fn hydrate_gateway_skeys_from_store(
    config: &mut Config,
    tenant: &TenantScope,
    store: &GatewaySkeyStore,
) -> Result<(), Error> {
    config.gateway.skeys = store.load(tenant).map_err(|error| Error::Invalid(error.to_string()))?;
    Ok(())
}

#[cfg(target_arch = "wasm32")]
static WASM_CONFIG_REVISION: AtomicU64 = AtomicU64::new(1);

#[cfg(target_arch = "wasm32")]
pub fn config_revision() -> u64 {
    WASM_CONFIG_REVISION.load(Ordering::Acquire)
}

#[cfg(not(target_arch = "wasm32"))]
type GatewaySkeyCacheKey = (PathBuf, String, String);

#[cfg(not(target_arch = "wasm32"))]
static GATEWAY_SKEY_CACHE: LazyLock<
    RwLock<
        HashMap<
            GatewaySkeyCacheKey,
            (crate::store::SqliteCacheStamp, Vec<config_gateway::GatewaySkey>),
        >,
    >,
> = LazyLock::new(|| RwLock::new(HashMap::new()));

#[cfg(not(target_arch = "wasm32"))]
fn load_gateway_skeys_sync(
    tenant: &TenantScope,
) -> Result<Vec<config_gateway::GatewaySkey>, Error> {
    let home =
        crate::runtime_home::config_home().map_err(|error| Error::Invalid(error.to_string()))?;
    #[cfg(any(test, feature = "test-support"))]
    let home = std::env::var_os("VW_MODEL_RECOVERY_TEST_ROOT").map(PathBuf::from).unwrap_or(home);
    let database =
        GlobalDatabase::for_home(home).map_err(|error| Error::Invalid(error.to_string()))?;
    let stamp_meta = crate::store::sqlite_cache_stamp(&database)
        .map_err(|error| Error::Invalid(error.to_string()))?;
    if let Some((ref db_path, stamp)) = stamp_meta {
        let key = (
            db_path.clone(),
            tenant.platform_id().as_ref().to_owned(),
            tenant.company_id().as_ref().to_owned(),
        );
        {
            let guard = GATEWAY_SKEY_CACHE.read().unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some((cached_stamp, skeys)) = guard.get(&key)
                && *cached_stamp == stamp
            {
                return Ok(skeys.clone());
            }
        }
        let skeys = GatewaySkeyStore::new(database)
            .map_err(|error| Error::Invalid(error.to_string()))?
            .load(tenant)
            .map_err(|error| Error::Invalid(error.to_string()))?;
        let mut guard = GATEWAY_SKEY_CACHE.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.len() >= 64 && !guard.contains_key(&key) {
            guard.clear();
        }
        guard.insert(key, (stamp, skeys.clone()));
        return Ok(skeys);
    }
    GatewaySkeyStore::new(database)
        .map_err(|error| Error::Invalid(error.to_string()))?
        .load(tenant)
        .map_err(|error| Error::Invalid(error.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn load_gateway_skeys_for_tenant(
    tenant: &TenantScope,
) -> Result<Vec<config_gateway::GatewaySkey>, Error> {
    if let Ok(home) = crate::runtime_home::config_home() {
        #[cfg(any(test, feature = "test-support"))]
        let home =
            std::env::var_os("VW_MODEL_RECOVERY_TEST_ROOT").map(PathBuf::from).unwrap_or(home);
        if let Ok(database) = GlobalDatabase::for_home(home)
            && let Ok(Some((db_path, stamp))) = crate::store::sqlite_cache_stamp_if_warm(&database)
        {
            let key = (
                db_path,
                tenant.platform_id().as_ref().to_owned(),
                tenant.company_id().as_ref().to_owned(),
            );
            let guard = GATEWAY_SKEY_CACHE.read().unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some((cached_stamp, skeys)) = guard.get(&key)
                && *cached_stamp == stamp
            {
                return Ok(skeys.clone());
            }
        }
    }
    let tenant = tenant.clone();
    let load = move || load_gateway_skeys_sync(&tenant);
    #[cfg(any(test, feature = "test-support"))]
    let load = agent_database::inherit_test_database_context(load);
    tokio::task::spawn_blocking(load)
        .await
        .map_err(|error| Error::Invalid(format!("join gateway skey load task: {error}")))?
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn replace_gateway_skeys_for_tenant(
    tenant: &TenantScope,
    skeys: &[config_gateway::GatewaySkey],
) -> Result<(), Error> {
    let tenant = tenant.clone();
    let skeys = skeys.to_vec();
    let replace = move || {
        let home = crate::runtime_home::config_home()
            .map_err(|error| Error::Invalid(error.to_string()))?;
        #[cfg(any(test, feature = "test-support"))]
        let home =
            std::env::var_os("VW_MODEL_RECOVERY_TEST_ROOT").map(PathBuf::from).unwrap_or(home);
        let database =
            GlobalDatabase::for_home(home).map_err(|error| Error::Invalid(error.to_string()))?;
        GatewaySkeyStore::new(database.clone())
            .map_err(|error| Error::Invalid(error.to_string()))?
            .replace_all(&tenant, &skeys)
            .map_err(|error| Error::Invalid(error.to_string()))?;
        crate::store::bump_config_revision_for_db(Some(&database));
        Ok(())
    };
    #[cfg(any(test, feature = "test-support"))]
    let replace = agent_database::inherit_test_database_context(replace);
    tokio::task::spawn_blocking(replace)
        .await
        .map_err(|error| Error::Invalid(format!("join gateway skey replacement task: {error}")))?
}

fn take_gateway_skeys_from_patch(
    patch: &mut Value,
) -> Result<Option<Vec<config_gateway::GatewaySkey>>, Error> {
    let Some(gateway) = patch.get_mut("gateway").and_then(Value::as_object_mut) else {
        return Ok(None);
    };
    let Some(skeys_value) = gateway.remove("skeys") else {
        return Ok(None);
    };
    let skeys = serde_json::from_value::<Vec<config_gateway::GatewaySkey>>(skeys_value)
        .map_err(Error::Json)?;
    Ok(Some(skeys))
}

static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    log::create(Some({
        let mut m = Map::new();
        m.insert("service".to_string(), Value::String("config".to_string()));
        m
    }))
});

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Json(serde_json::Error),
    Yaml(serde_yaml::Error),
    Storage(storage::Error),
    Invalid(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{}", e),
            Error::Json(e) => write!(f, "{}", e),
            Error::Yaml(e) => write!(f, "{}", e),
            Error::Storage(e) => write!(f, "{}", e),
            Error::Invalid(e) => write!(f, "{}", e),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Error::Io(value)
    }
}

impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        Error::Json(value)
    }
}

impl From<serde_yaml::Error> for Error {
    fn from(value: serde_yaml::Error) -> Self {
        Error::Yaml(value)
    }
}

impl From<storage::Error> for Error {
    fn from(value: storage::Error) -> Self {
        Error::Storage(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub config: Value,
    pub directories: Vec<String>,
}

#[cfg(test)]
fn deduplicate_plugins(plugins: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::<String>::new();
    let mut out = Vec::new();
    for spec in plugins.into_iter().rev() {
        let name = plugin_name(&spec);
        if seen.insert(name) {
            out.push(spec);
        }
    }
    out.reverse();
    out
}

#[cfg(test)]
fn plugin_name(spec: &str) -> String {
    if let Some(rest) = spec.strip_prefix("file://") {
        let p = rest.trim_start_matches('/');
        let path = Path::new("/").join(p);
        return path.file_stem().and_then(|s| s.to_str()).unwrap_or(spec).to_string();
    }
    let last_at = spec.rfind('@');
    if let Some(i) = last_at
        && i > 0
    {
        return spec[..i].to_string();
    }
    spec.to_string()
}

fn merge_json_value(target: &mut Value, patch: Value) {
    match (target, patch) {
        (Value::Object(target_obj), Value::Object(patch_obj)) => {
            for (key, patch_value) in patch_obj {
                if patch_value.is_null() {
                    target_obj.remove(&key);
                    continue;
                }

                if let Some(current) = target_obj.get_mut(&key) {
                    merge_json_value(current, patch_value);
                } else {
                    target_obj.insert(key, patch_value);
                }
            }
        }
        (target_value, patch_value) => {
            *target_value = patch_value;
        }
    }
}

pub async fn get_arc() -> Arc<Config> {
    match get_global_for_tenant_arc(&TenantScope::default()).await {
        Ok(config) => config,
        Err(err) => {
            LOGGER.info(
                "load_failed",
                Some({
                    let mut m = Map::new();
                    m.insert("error".to_string(), Value::String(err.to_string()));
                    m
                }),
            );
            Arc::new(Config::default())
        }
    }
}

pub async fn get() -> Config {
    (*get_arc().await).clone()
}

pub async fn get_global_for_tenant_arc_with_version(
    tenant: &TenantScope,
) -> Result<(Arc<Config>, Option<ConfigCacheVersion>), Error> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        schema::config_load::load_or_init_config_arc_for_tenant(tenant, None, true, true)
            .await
            .map_err(|error| Error::Invalid(error.to_string()))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let (config, version) =
            schema::config_load::load_or_init_config_arc_for_tenant(tenant, None, true, false)
                .await
                .map_err(|error| Error::Invalid(error.to_string()))?;
        let mut owned = (*config).clone();
        owned.gateway.skeys = load_gateway_skeys_for_tenant(tenant).await?;
        Ok((Arc::new(owned), version))
    }
}

pub async fn get_global_for_tenant_arc(tenant: &TenantScope) -> Result<Arc<Config>, Error> {
    get_global_for_tenant_arc_with_version(tenant).await.map(|(config, _)| config)
}

pub async fn get_global_for_tenant(tenant: &TenantScope) -> Result<Config, Error> {
    get_global_for_tenant_arc(tenant).await.map(|config| (*config).clone())
}

pub async fn get_global_for_tenant_without_env(tenant: &TenantScope) -> Result<Config, Error> {
    schema::load_or_init_config_for_tenant_without_env(tenant, None)
        .await
        .map_err(|error| Error::Invalid(error.to_string()))
}

pub async fn get_project_for_tenant_arc_with_version(
    tenant: &TenantScope,
    project_root: &Path,
) -> Result<(Arc<Config>, Option<ConfigCacheVersion>), Error> {
    schema::config_load::load_or_init_config_arc_for_tenant(tenant, Some(project_root), true, false)
        .await
        .map_err(|error| Error::Invalid(error.to_string()))
}

pub async fn get_project_for_tenant_arc(
    tenant: &TenantScope,
    project_root: &Path,
) -> Result<Arc<Config>, Error> {
    get_project_for_tenant_arc_with_version(tenant, project_root).await.map(|(config, _)| config)
}

pub async fn get_project_for_tenant(
    tenant: &TenantScope,
    project_root: &Path,
) -> Result<Config, Error> {
    get_project_for_tenant_arc(tenant, project_root).await.map(|config| (*config).clone())
}

pub async fn get_project(project_root: &Path) -> Result<Config, Error> {
    get_project_for_tenant(&TenantScope::default(), project_root).await
}

pub async fn get_project_without_env(project_root: &Path) -> Result<Config, Error> {
    schema::load_or_init_config_for_tenant_without_env(&TenantScope::default(), Some(project_root))
        .await
        .map_err(|error| Error::Invalid(error.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_project_blocking(project_root: &Path) -> Result<Config, Error> {
    schema::config_load::load_or_init_config_arc_sync(
        &TenantScope::default(),
        Some(project_root),
        true,
        false,
    )
    .map(|(config, _)| (*config).clone())
    .map_err(|error| Error::Invalid(error.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_project_without_env_blocking(project_root: &Path) -> Result<Config, Error> {
    schema::config_load::load_or_init_config_arc_sync(
        &TenantScope::default(),
        Some(project_root),
        false,
        false,
    )
    .map(|(config, _)| (*config).clone())
    .map_err(|error| Error::Invalid(error.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_blocking() -> Config {
    match schema::config_load::load_or_init_config_arc_sync(
        &TenantScope::default(),
        None,
        true,
        true,
    ) {
        Ok((config, _)) => (*config).clone(),
        Err(err) => {
            LOGGER.info(
                "load_failed",
                Some({
                    let mut m = Map::new();
                    m.insert("error".to_string(), Value::String(err.to_string()));
                    m
                }),
            );
            Config::default()
        }
    }
}

pub async fn load_from_path_without_env(
    config_path: &Path,
    workspace_dir: PathBuf,
) -> Result<Config, Error> {
    let vibewindow_dir = config_path
        .parent()
        .ok_or_else(|| Error::Invalid("config path must have a parent directory".to_string()))?;

    if let Some(config) = schema::config_load::load_config_from_json_root(
        config_path,
        workspace_dir.clone(),
        vibewindow_dir,
        schema::workspace::ConfigResolutionSource::DefaultConfigDir,
    )
    .await
    .map_err(|error| Error::Invalid(error.to_string()))?
    {
        return Ok(config);
    }

    schema::config_load::load_config_from_toml_path(
        config_path,
        workspace_dir,
        vibewindow_dir,
        schema::workspace::ConfigResolutionSource::DefaultConfigDir,
    )
    .await
    .map_err(|error| Error::Invalid(error.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_from_path_without_env_blocking(
    config_path: &Path,
    workspace_dir: PathBuf,
) -> Result<Config, Error> {
    match tokio::runtime::Handle::try_current() {
        Ok(_) => std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(1)
                        .enable_all()
                        .build()
                        .map_err(|error| {
                            Error::Invalid(format!("failed to build runtime: {error}"))
                        })?
                        .block_on(load_from_path_without_env(config_path, workspace_dir))
                })
                .join()
                .unwrap_or_else(|_| Err(Error::Invalid("runtime worker panicked".into())))
        }),
        Err(_) => match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime.block_on(load_from_path_without_env(config_path, workspace_dir)),
            Err(error) => Err(Error::Invalid(format!("failed to build runtime: {error}"))),
        },
    }
}

pub async fn remove_global_provider(provider_id: &str) -> Result<(), Error> {
    let provider_id = provider_id.trim();
    if provider_id.is_empty() {
        return Err(Error::Invalid("provider_id must not be empty".to_string()));
    }

    let mut config = load_or_init_config().await.map_err(|e| Error::Invalid(e.to_string()))?;
    config.providers.remove(provider_id);
    save_config(&config).await.map_err(|e| Error::Invalid(e.to_string()))
}

#[cfg(any(test, feature = "test-support"))]
tokio::task_local! {
    pub static GLOBAL_CONFIG_PATCH_READ_BARRIER: std::sync::Arc<tokio::sync::Barrier>;
}

pub async fn update_global_for_tenant(tenant: &TenantScope, patch: Value) -> Result<(), Error> {
    update_global_for_tenant_with_candidate(tenant, patch, |_| Ok(())).await
}

pub async fn update_global_for_tenant_with_candidate<T>(
    tenant: &TenantScope,
    mut patch: Value,
    prepare: impl Fn(&Config) -> Result<T, Error>,
) -> Result<T, Error> {
    if !patch.is_object() {
        return Err(Error::Invalid("config patch must be a JSON object".to_string()));
    }

    schema::validate_agent_profile_patch(&patch)
        .map_err(|error| Error::Invalid(error.to_string()))?;
    let gateway_skeys = take_gateway_skeys_from_patch(&mut patch)?;

    #[cfg(not(target_arch = "wasm32"))]
    {
        let skeys = gateway_skeys
            .as_deref()
            .map(GatewaySkeyReplacement::new)
            .transpose()
            .map_err(|error| Error::Invalid(error.to_string()))?
            .map(std::sync::Arc::new);
        let source = schema::TenantConfigSource::open(None)
            .await
            .map_err(|error| Error::Invalid(error.to_string()))?;
        let read_snapshot = || async {
            source.read_for_patch(tenant).await.map_err(|error| Error::Invalid(error.to_string()))
        };
        let mut snapshot = read_snapshot().await?;
        #[cfg(any(test, feature = "test-support"))]
        if let Ok(barrier) = GLOBAL_CONFIG_PATCH_READ_BARRIER.try_with(std::sync::Arc::clone) {
            barrier.wait().await;
        }

        const MAX_ATTEMPTS: usize = 8;
        for attempt in 1..=MAX_ATTEMPTS {
            let (mut current, expected) = snapshot;
            current.gateway.skeys = load_gateway_skeys_for_tenant(tenant).await?;
            let next = merge_global_config_patch(&current, patch.clone())?;
            let candidate = prepare(&next)?;
            let payload = schema::encode_config_for_storage(&next)
                .map_err(|error| Error::Invalid(error.to_string()))?;
            let store = source.store.clone();
            let write_tenant = tenant.clone();
            let write_skeys = skeys.clone();
            let written = tokio::task::spawn_blocking(move || {
                store.compare_and_swap(
                    &write_tenant,
                    expected.as_deref(),
                    &payload,
                    write_skeys.as_deref(),
                )
            })
            .await
            .map_err(|error| Error::Invalid(format!("join system config write task: {error}")))?
            .map_err(|error| Error::Invalid(error.to_string()))?;
            if written {
                return Ok(candidate);
            }
            if attempt == MAX_ATTEMPTS {
                break;
            }
            snapshot = read_snapshot().await?;
        }
        Err(Error::Invalid("tenant system config changed concurrently; retry the patch".into()))
    }

    #[cfg(target_arch = "wasm32")]
    {
        let current = get_global_for_tenant(tenant).await?;
        let mut next = merge_global_config_patch(&current, patch)?;
        let candidate = prepare(&next)?;
        if let Some(skeys) = gateway_skeys {
            replace_gateway_skeys_for_tenant(tenant, &skeys).await?;
            next.gateway.skeys = load_gateway_skeys_for_tenant(tenant).await?;
        }
        validate_config(&next).map_err(|error| Error::Invalid(error.to_string()))?;
        schema::save_config_for_tenant(&next, tenant)
            .await
            .map_err(|error| Error::Invalid(error.to_string()))?;
        WASM_CONFIG_REVISION.fetch_add(1, Ordering::AcqRel);
        Ok(candidate)
    }
}

fn merge_global_config_patch(current: &Config, mut patch: Value) -> Result<Config, Error> {
    if let Some(server) = patch.as_object_mut().and_then(|patch| patch.remove("mcpServerToAdd")) {
        let name = server
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| Error::Invalid("mcpServerToAdd requires a server name".into()))?;
        if patch.get("mcpServers").is_some() {
            return Err(Error::Invalid("mcpServerToAdd cannot accompany mcpServers".into()));
        }
        let mut servers = current.mcp_servers.clone();
        match servers.iter().find(|entry| entry["name"].as_str().map(str::trim) == Some(name)) {
            Some(entry) if entry == &server => {}
            Some(_) => {
                return Err(Error::Invalid("An MCP server with this name already exists".into()));
            }
            None => servers.push(server),
        }
        patch["mcpServers"] = Value::Array(servers);
    }
    if let Some(change) = patch.as_object_mut().and_then(|patch| patch.remove("mcpServerToReplace"))
    {
        let previous = &change["previous"];
        let replacement = &change["replacement"];
        let name = previous
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| Error::Invalid("mcpServerToReplace requires a server name".into()))?;
        if replacement.get("name").and_then(Value::as_str).map(str::trim) != Some(name)
            || patch.get("mcpServers").is_some()
        {
            return Err(Error::Invalid("Invalid MCP server replacement".into()));
        }
        let mut servers = current.mcp_servers.clone();
        let entry = servers
            .iter_mut()
            .find(|entry| entry["name"].as_str().map(str::trim) == Some(name))
            .ok_or_else(|| Error::Invalid("MCP server was removed during installation".into()))?;
        if &*entry != previous && &*entry != replacement {
            return Err(Error::Invalid("MCP server changed during installation".into()));
        }
        *entry = replacement.clone();
        patch["mcpServers"] = Value::Array(servers);
    }
    schema::seed_agent_profile_patch(current, &mut patch)
        .map_err(|error| Error::Invalid(error.to_string()))?;
    let mut merged = serde_json::to_value(current).map_err(Error::Json)?;
    merge_json_value(&mut merged, patch);

    let mut next = serde_json::from_value::<Config>(merged).map_err(Error::Json)?;
    schema::restore_masked_channel_credentials(&mut next.channels_config, &current.channels_config);
    let channels = &mut next.channels_config;
    let instances = &channels.wecom_instances;
    channels.wecom_cron_display_names.retain(|id, name| {
        !name.trim().is_empty()
            && schema::WeComConfig::is_cron_instance(id)
            && instances.iter().any(|instance| &instance.id == id)
    });
    validate_config_update(current, &next)?;
    next.workspace_dir = current.workspace_dir.clone();
    next.config_path = current.config_path.clone();
    validate_config(&next).map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(next)
}

pub fn validate_config_update(current: &Config, next: &Config) -> Result<(), Error> {
    crate::schema::config_validate::validate_builtin_mcp_servers_retained(
        &current.mcp_servers,
        &next.mcp_servers,
    )
    .map_err(|error| Error::Invalid(error.to_string()))
}

pub async fn update_global(patch: Value) -> Result<(), Error> {
    update_global_for_tenant(&TenantScope::default(), patch).await
}

pub async fn update_project_for_tenant(
    tenant: &TenantScope,
    project_root: &Path,
    patch: Value,
) -> Result<Config, Error> {
    if patch.get("agents").is_some() {
        return Err(Error::Invalid(
            "agents are global; update tenant global config instead".into(),
        ));
    }
    schema::update_project_config_for_tenant(tenant, project_root, patch)
        .await
        .map_err(|error| Error::Invalid(error.to_string()))
}

pub async fn update_project(project_root: &Path, patch: Value) -> Result<Config, Error> {
    update_project_for_tenant(&TenantScope::default(), project_root, patch).await
}

pub async fn update_project_from_configs(
    project_root: &Path,
    before: &Config,
    after: &Config,
) -> Result<Config, Error> {
    schema::update_project_config_from_configs(project_root, before, after)
        .await
        .map_err(|error| Error::Invalid(error.to_string()))
}

pub async fn update(patch: Value) -> Result<(), Error> {
    update_global(patch).await
}

pub async fn get_global() -> Config {
    get().await
}

pub async fn directories() -> Vec<String> {
    Vec::new()
}

#[cfg(target_arch = "wasm32")]
pub async fn load_gateway_skeys_for_tenant(
    _: &TenantScope,
) -> Result<Vec<config_gateway::GatewaySkey>, Error> {
    Err(Error::Invalid("Gateway skey storage is not supported in WASM".into()))
}
#[cfg(target_arch = "wasm32")]
pub async fn replace_gateway_skeys_for_tenant(
    _: &TenantScope,
    _: &[config_gateway::GatewaySkey],
) -> Result<(), Error> {
    Err(Error::Invalid("Gateway skey storage is not supported in WASM".into()))
}

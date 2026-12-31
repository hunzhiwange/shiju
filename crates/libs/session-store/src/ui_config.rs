use std::collections::HashMap;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use anyhow::{Context, Result};
use serde_json::Value;
use vw_api_transport::id::{DEFAULT_USER_ID, TenantScope};

use agent_database::GlobalDatabase;
use agent_database::config::DatabaseProvider;
use app_settings_store::settings_store::GatewaySettingsStore;

const UI_CONFIG_NAMESPACE: &str = "desktop.preferences";
const UI_CONFIG_KEY: &str = "default";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SettingsFileIdentity {
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    #[cfg(not(unix))]
    created: Option<std::time::SystemTime>,
    was_non_empty: bool,
}

impl SettingsFileIdentity {
    fn from_metadata(meta: &std::fs::Metadata) -> Self {
        Self {
            #[cfg(unix)]
            dev: meta.dev(),
            #[cfg(unix)]
            ino: meta.ino(),
            #[cfg(not(unix))]
            created: meta.created().ok(),
            was_non_empty: meta.len() > 0,
        }
    }

    fn matches(&self, current: &std::fs::Metadata) -> bool {
        if !current.is_file() {
            return false;
        }
        if self.was_non_empty && current.len() == 0 {
            return false;
        }
        #[cfg(unix)]
        {
            self.dev == current.dev() && self.ino == current.ino()
        }
        #[cfg(not(unix))]
        {
            self.created == current.created().ok()
        }
    }
}

#[derive(Clone)]
struct CachedSettingsStore {
    store: GatewaySettingsStore,
    identity: Option<SettingsFileIdentity>,
}

static RUNTIME_SETTINGS_STORES: LazyLock<Mutex<HashMap<PathBuf, CachedSettingsStore>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn config_namespace(tenant: &TenantScope) -> &'static str {
    if tenant.user_id().as_ref() == DEFAULT_USER_ID {
        UI_CONFIG_NAMESPACE
    } else {
        "desktop.user-preferences"
    }
}
fn config_key(tenant: &TenantScope) -> &str {
    let user_id = tenant.user_id().as_ref();
    if user_id == DEFAULT_USER_ID { UI_CONFIG_KEY } else { user_id }
}

pub fn load_app_config(tenant: &TenantScope) -> Value {
    load_app_config_from_store_result(runtime_settings_store(), tenant)
}

pub fn load_app_config_result(tenant: &TenantScope) -> Result<Value> {
    load_app_config_from_store(&runtime_settings_store()?, tenant)
}

pub fn set_config_field(tenant: &TenantScope, key: &str, value: Value) {
    set_config_field_with_store_result(runtime_settings_store(), tenant, key, value);
}

pub fn set_config_field_result(tenant: &TenantScope, key: &str, value: Value) -> Result<()> {
    set_config_field_in_store(&runtime_settings_store()?, tenant, key, value)
}

fn load_app_config_from_store_result(
    store: Result<GatewaySettingsStore>,
    tenant: &TenantScope,
) -> Value {
    store.and_then(|store| load_app_config_from_store(&store, tenant)).unwrap_or_else(|error| {
        tracing::error!(target: "vw_agent", error = %error, "load desktop UI config failed");
        serde_json::json!({})
    })
}

fn set_config_field_with_store_result(
    store: Result<GatewaySettingsStore>,
    tenant: &TenantScope,
    key: &str,
    value: Value,
) {
    let result = store.and_then(|store| set_config_field_in_store(&store, tenant, key, value));
    if let Err(error) = result {
        tracing::error!(target: "vw_agent", error = %error, "save desktop UI config failed");
    }
}

fn load_app_config_from_store(store: &GatewaySettingsStore, tenant: &TenantScope) -> Result<Value> {
    let Some(payload) = store.get(tenant, config_namespace(tenant), config_key(tenant))? else {
        return Ok(serde_json::json!({}));
    };
    let cfg: Value = serde_json::from_str(&payload).context("decode desktop UI config")?;
    if let Some(selections) = cfg.get("acp_session_models") {
        validate_acp_session_models(selections)?;
    }
    Ok(if cfg.is_object() { cfg } else { serde_json::json!({}) })
}

fn set_config_field_in_store(
    store: &GatewaySettingsStore,
    tenant: &TenantScope,
    key: &str,
    value: Value,
) -> Result<()> {
    if key == "acp_session_models" {
        validate_acp_session_models(&value)?;
    }
    let mut cfg = load_app_config_from_store(store, tenant)?;
    if let Some(obj) = cfg.as_object_mut() {
        obj.insert(key.to_string(), value);
    }

    let payload = serde_json::to_string(&cfg).context("encode desktop UI config")?;
    store.upsert(tenant, config_namespace(tenant), config_key(tenant), &payload)
}

fn validate_acp_session_models(value: &Value) -> Result<()> {
    let selections: std::collections::HashMap<
        vw_api_transport::SessionId,
        vw_api_acp_model::acp_model_source::AcpSessionModelSelection,
    > = serde_json::from_value(value.clone()).context("decode ACP session model selections")?;
    if selections.keys().any(|id| id.as_ref().trim().is_empty()) {
        anyhow::bail!("ACP model selection requires a nonempty session ID");
    }
    Ok(())
}

#[cfg(test)]
thread_local! {
    static TEST_SETTINGS_HOME: std::cell::RefCell<Option<PathBuf>> = const {
        std::cell::RefCell::new(None)
    };
}

#[cfg(test)]
pub(crate) struct TestSettingsHomeOverride {
    previous: Option<PathBuf>,
}

#[cfg(test)]
impl Drop for TestSettingsHomeOverride {
    fn drop(&mut self) {
        TEST_SETTINGS_HOME.with(|slot| {
            *slot.borrow_mut() = self.previous.take();
        });
    }
}

#[cfg(test)]
pub(crate) fn override_settings_home_for_test(home: PathBuf) -> TestSettingsHomeOverride {
    let previous = TEST_SETTINGS_HOME.with(|slot| slot.borrow_mut().replace(home));
    TestSettingsHomeOverride { previous }
}

pub(crate) fn runtime_settings_store() -> Result<GatewaySettingsStore> {
    #[cfg(test)]
    if let Some(home) = TEST_SETTINGS_HOME.with(|slot| slot.borrow().clone()) {
        return runtime_settings_store_for_home(&home);
    }
    runtime_settings_store_for_home(&agent_paths::paths().home)
}

pub(crate) fn runtime_settings_store_for_home(home: &Path) -> Result<GatewaySettingsStore> {
    let database =
        GlobalDatabase::for_home(home).context("open shared database for desktop UI config")?;
    let (cache_key, is_sqlite) = match database.provider() {
        DatabaseProvider::Sqlite => (
            database
                .sqlite_path()
                .map(Path::to_path_buf)
                .unwrap_or_else(|_| config_runtime_paths::global_database_path(home)),
            true,
        ),
        DatabaseProvider::Postgres => {
            (config_runtime_paths::global_database_config_path(home), false)
        }
    };
    {
        let cache = RUNTIME_SETTINGS_STORES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(entry) = cache.get(&cache_key) {
            if !is_sqlite {
                return Ok(entry.store.clone());
            }
            if let (Some(expected), Ok(meta)) = (entry.identity, std::fs::metadata(&cache_key))
                && expected.matches(&meta)
            {
                return Ok(entry.store.clone());
            }
        }
    }

    if is_sqlite
        && !cache_key.exists()
        && let Some(parent) = cache_key.parent()
    {
        let _ = std::fs::create_dir_all(parent);
    }

    let store =
        GatewaySettingsStore::new(database).context("initialize desktop UI config store")?;
    let identity = if is_sqlite {
        std::fs::metadata(&cache_key).ok().map(|meta| SettingsFileIdentity::from_metadata(&meta))
    } else {
        None
    };
    let mut cache = RUNTIME_SETTINGS_STORES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if cache.len() >= 64 {
        cache.retain(|path, _| path.exists());
    }
    cache.insert(cache_key, CachedSettingsStore { store: store.clone(), identity });
    Ok(store)
}
#[cfg(test)]
#[path = "ui_config_tests.rs"]
mod ui_config_tests;

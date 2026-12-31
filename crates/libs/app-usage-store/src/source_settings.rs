use std::collections::BTreeMap;
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use vw_api_transport::id::ProjectScope;

use super::store::UsageStoreError;

type RevisionListener = Arc<dyn Fn() + Send + Sync>;

static HAS_REVISION_LISTENERS: AtomicBool = AtomicBool::new(false);
static REVISION_LISTENERS: OnceLock<Mutex<Vec<RevisionListener>>> = OnceLock::new();

pub fn register_statistics_revision_listener(listener: RevisionListener) {
    let listeners = REVISION_LISTENERS.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut guard) = listeners.lock() {
        guard.push(listener);
        HAS_REVISION_LISTENERS.store(true, Ordering::Release);
    }
}

pub fn notify_statistics_revision_changed() {
    if !HAS_REVISION_LISTENERS.load(Ordering::Acquire) {
        return;
    }
    let Some(listeners) = REVISION_LISTENERS.get() else {
        return;
    };
    let snapshot: Vec<_> = match listeners.lock() {
        Ok(guard) => guard.clone(),
        Err(_) => return,
    };
    for listener in snapshot {
        listener();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsageSourceSettings {
    pub scan_enabled: bool,
    pub show_usage: bool,
    pub refresh_seconds: Option<u32>,
}

impl Default for UsageSourceSettings {
    fn default() -> Self {
        Self { scan_enabled: true, show_usage: true, refresh_seconds: None }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageSourceState {
    pub settings: UsageSourceSettings,
    pub settings_revision: u64,
    pub statistics_revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceSettingsError {
    InvalidInput,
    RevisionConflict,
    StorageUnavailable,
}
impl std::fmt::Display for SourceSettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for SourceSettingsError {}
fn storage(_: rusqlite::Error) -> SourceSettingsError {
    SourceSettingsError::StorageUnavailable
}

pub fn statistics_scope_key(
    scope: &ProjectScope,
    host: &str,
    app: &str,
) -> Result<String, SourceSettingsError> {
    if [host, app].iter().any(|value| value.trim().is_empty() || value.contains('\0')) {
        return Err(SourceSettingsError::InvalidInput);
    }
    serde_json::to_string(&(scope, host, app)).map_err(|_| SourceSettingsError::InvalidInput)
}

fn statistics_scope_prefix_bounds(
    scope: &ProjectScope,
    host: &str,
) -> Result<(String, String), SourceSettingsError> {
    if host.trim().is_empty() || host.contains('\0') {
        return Err(SourceSettingsError::InvalidInput);
    }
    let encoded =
        serde_json::to_string(&(scope, host)).map_err(|_| SourceSettingsError::InvalidInput)?;
    let stem = encoded.strip_suffix(']').ok_or(SourceSettingsError::InvalidInput)?;
    Ok((format!("{stem},"), format!("{stem}-")))
}

pub fn load_scope_revisions(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
) -> Result<BTreeMap<String, u64>, SourceSettingsError> {
    let (lower, upper) = statistics_scope_prefix_bounds(scope, host)?;
    let mut statement = connection
        .prepare_cached(
            "SELECT scope_key, revision FROM usage_statistics_revisions
             WHERE scope_key >= ?1 AND scope_key < ?2",
        )
        .map_err(storage)?;
    let mut rows = statement.query(params![lower, upper]).map_err(storage)?;
    let mut result = BTreeMap::new();
    while let Some(row) = rows.next().map_err(storage)? {
        let key: String = row.get(0).map_err(storage)?;
        let (owner, target, app): (ProjectScope, String, String) =
            serde_json::from_str(&key).map_err(|_| SourceSettingsError::StorageUnavailable)?;
        if owner == *scope && target == host {
            result.insert(app, row.get(1).map_err(storage)?);
        }
    }
    Ok(result)
}

pub fn initialize_source_settings(connection: &Connection) -> Result<(), SourceSettingsError> {
    connection
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS usage_source_settings (
            scope_key TEXT PRIMARY KEY NOT NULL,
            payload_json TEXT NOT NULL,
            settings_revision INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS usage_scan_preferences (
            scope_key TEXT PRIMARY KEY NOT NULL,
            enabled INTEGER NOT NULL,
            refresh_seconds INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS usage_statistics_revisions (
            scope_key TEXT PRIMARY KEY NOT NULL,
            revision INTEGER NOT NULL
        );",
        )
        .map_err(storage)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsageScanPreferences {
    pub enabled: bool,
    pub refresh_seconds: u32,
}

pub fn load_scan_preferences(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
) -> Result<Option<UsageScanPreferences>, SourceSettingsError> {
    let key = statistics_scope_key(scope, host, "scan")?;
    connection
        .prepare_cached(
            "SELECT enabled,refresh_seconds FROM usage_scan_preferences WHERE scope_key=?1",
        )
        .and_then(|mut statement| {
            statement
                .query_row([&key], |row| {
                    Ok(UsageScanPreferences { enabled: row.get(0)?, refresh_seconds: row.get(1)? })
                })
                .optional()
        })
        .map_err(storage)
}

pub fn save_scan_preferences(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    preferences: UsageScanPreferences,
) -> Result<(), SourceSettingsError> {
    if preferences.refresh_seconds == 0 {
        return Err(SourceSettingsError::InvalidInput);
    }
    let key = statistics_scope_key(scope, host, "scan")?;
    connection
        .prepare_cached(
            "INSERT INTO usage_scan_preferences VALUES (?1,?2,?3)
             ON CONFLICT(scope_key) DO UPDATE SET enabled=excluded.enabled,refresh_seconds=excluded.refresh_seconds",
        )
        .and_then(|mut statement| {
            statement.execute(params![key, preferences.enabled, preferences.refresh_seconds])
        })
        .map_err(storage)?;
    Ok(())
}

pub fn scan_refresh_seconds(sources: impl Iterator<Item = UsageSourceSettings>) -> u32 {
    sources
        .filter(|source| source.scan_enabled)
        .filter_map(|source| source.refresh_seconds.filter(|seconds| *seconds > 0))
        .min()
        .unwrap_or(vw_api_usage::DEFAULT_USAGE_SCAN_REFRESH_SECONDS)
}

pub fn load_source_settings(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    app: &str,
) -> Result<UsageSourceState, SourceSettingsError> {
    let key = statistics_scope_key(scope, host, app)?;
    let row: Option<(String, u64)> = connection
        .prepare_cached(
            "SELECT payload_json, settings_revision FROM usage_source_settings WHERE scope_key=?1",
        )
        .and_then(|mut statement| {
            statement.query_row([&key], |row| Ok((row.get(0)?, row.get(1)?))).optional()
        })
        .map_err(storage)?;
    let (settings, settings_revision) = match row {
        Some((payload, revision)) => (
            serde_json::from_str(&payload).map_err(|_| SourceSettingsError::StorageUnavailable)?,
            revision,
        ),
        None => (UsageSourceSettings::default(), 0),
    };
    let statistics_revision = connection
        .prepare_cached("SELECT revision FROM usage_statistics_revisions WHERE scope_key=?1")
        .and_then(|mut statement| statement.query_row([&key], |row| row.get(0)).optional())
        .map_err(storage)?
        .unwrap_or(0);
    Ok(UsageSourceState { settings, settings_revision, statistics_revision })
}

pub fn save_source_settings(
    connection: &mut Connection,
    scope: &ProjectScope,
    host: &str,
    app: &str,
    expected_revision: u64,
    settings: UsageSourceSettings,
) -> Result<UsageSourceState, SourceSettingsError> {
    if settings.refresh_seconds == Some(0) {
        return Err(SourceSettingsError::InvalidInput);
    }
    let key = statistics_scope_key(scope, host, app)?;
    let transaction =
        connection.transaction_with_behavior(TransactionBehavior::Immediate).map_err(storage)?;
    let old = load_source_settings(&transaction, scope, host, app)?;
    if old.settings_revision != expected_revision {
        return Err(SourceSettingsError::RevisionConflict);
    }
    let changed = old.settings != settings;
    if changed {
        let revision = expected_revision
            .checked_add(1)
            .filter(|value| *value <= i64::MAX as u64)
            .ok_or(SourceSettingsError::StorageUnavailable)?;
        let payload =
            serde_json::to_string(&settings).map_err(|_| SourceSettingsError::InvalidInput)?;
        transaction
            .prepare_cached(
                "INSERT INTO usage_source_settings VALUES (?1,?2,?3)
                 ON CONFLICT(scope_key) DO UPDATE SET payload_json=excluded.payload_json,
                 settings_revision=excluded.settings_revision",
            )
            .and_then(|mut statement| statement.execute(params![key, payload, revision]))
            .map_err(storage)?;
        advance_statistics_revision(&transaction, scope, host, app)
            .map_err(|_| SourceSettingsError::StorageUnavailable)?;
    }
    let state = load_source_settings(&transaction, scope, host, app)?;
    transaction.commit().map_err(storage)?;
    if changed {
        notify_statistics_revision_changed();
    }
    Ok(state)
}

pub fn advance_statistics_revision(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    host: &str,
    app: &str,
) -> Result<(), UsageStoreError> {
    let key = statistics_scope_key(scope, host, app).map_err(|_| UsageStoreError::InvalidInput)?;
    let changed = transaction
        .prepare_cached(
            "INSERT INTO usage_statistics_revisions VALUES (?1,1)
             ON CONFLICT(scope_key) DO UPDATE SET revision=revision+1
             WHERE revision < 9223372036854775807",
        )
        .and_then(|mut statement| statement.execute([key]))
        .map_err(|_| UsageStoreError::StorageUnavailable)?;
    if changed != 1 {
        return Err(UsageStoreError::StorageUnavailable);
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UsageCacheUpdated {
    Script {
        #[serde(rename = "appType")]
        app: String,
        #[serde(rename = "providerId")]
        provider_id: String,
    },
    Subscription {
        #[serde(rename = "appType")]
        app: String,
    },
}

use std::collections::HashMap;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use vw_api_transport::id::TenantScope;

use agent_database::GlobalDatabase;
use agent_database::config::DatabaseProvider;
use secret_store::gateway_skey_store::GatewaySkeyReplacement;

mod postgres;
mod sections;

use postgres::PostgresSystemConfigStore;
use sections::{ConfigSnapshot, DELETE_SECTION, INSERT_TENANT, READ_CONFIG, UPSERT_SECTION};

const SYSTEM_CONFIGS_SCHEMA: &str =
    concat!("BEGIN IMMEDIATE;\n", include_str!("store/schema.sql"), "\nCOMMIT;");
const SYSTEM_CONFIG_SCHEMA_KEY: &str = "system_config";
const SQLITE_SENTINEL_CACHE_CAPACITY: usize = 64;

static CONFIG_REVISION: AtomicU64 = AtomicU64::new(1);
static CONFIG_REVISION_WATCH: LazyLock<tokio::sync::watch::Sender<u64>> =
    LazyLock::new(|| tokio::sync::watch::channel(1).0);
static NEXT_SENTINEL_EPOCH: AtomicU64 = AtomicU64::new(1);
static SENTINEL_ACCESS_TICK: AtomicU64 = AtomicU64::new(1);
static SQLITE_VERSION_SENTINELS: LazyLock<Mutex<HashMap<PathBuf, SqliteVersionSentinel>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static SQLITE_DB_WRITE_REVISIONS: LazyLock<Mutex<HashMap<PathBuf, u64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn config_revision() -> u64 {
    CONFIG_REVISION.load(Ordering::Acquire)
}

pub fn subscribe_config_changes() -> tokio::sync::watch::Receiver<u64> {
    CONFIG_REVISION_WATCH.subscribe()
}

pub(crate) fn bump_config_revision() -> u64 {
    let next = CONFIG_REVISION.fetch_add(1, Ordering::AcqRel) + 1;
    let _ = CONFIG_REVISION_WATCH.send(next);
    next
}

pub(crate) fn bump_config_revision_for_db(database: Option<&GlobalDatabase>) -> u64 {
    if let Some(database) = database
        && database.provider() == DatabaseProvider::Sqlite
        && let Ok(path) = database.sqlite_path()
    {
        let canonical = canonicalize_or_absolute(path);
        let mut guard =
            SQLITE_DB_WRITE_REVISIONS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.len() >= 256 && !guard.contains_key(&canonical) {
            guard.retain(|candidate, _| candidate.exists());
        }
        let rev = guard.entry(canonical).or_insert(0);
        *rev = rev.wrapping_add(1);
    }
    bump_config_revision()
}

fn db_write_revision_for_path(canonical: &Path) -> u64 {
    SQLITE_DB_WRITE_REVISIONS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(canonical)
        .copied()
        .unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileIdentity {
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    #[cfg(not(unix))]
    created: Option<SystemTime>,
    was_non_empty: bool,
}

impl FileIdentity {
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

struct SqliteVersionSentinel {
    identity: FileIdentity,
    connection: Connection,
    epoch: u64,
    last_data_version: i64,
    last_db_write_revision: u64,
    last_used: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SqliteCacheStamp {
    pub(crate) sentinel_epoch: u64,
    pub(crate) data_version: i64,
    pub(crate) db_write_revision: u64,
}

impl SqliteCacheStamp {
    pub(crate) fn should_replace(existing: Self, candidate: Self) -> bool {
        existing.sentinel_epoch != candidate.sentinel_epoch
            || (candidate.data_version, candidate.db_write_revision)
                >= (existing.data_version, existing.db_write_revision)
    }
}

fn canonicalize_or_absolute(path: &Path) -> PathBuf {
    if let Ok(canonical) = std::fs::canonicalize(path) {
        return canonical;
    }
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::env::current_dir().map_or_else(|_| path.to_path_buf(), |cwd| cwd.join(path))
}

fn query_data_version(connection: &Connection) -> Result<i64> {
    connection
        .query_row("PRAGMA data_version", [], |row| row.get(0))
        .context("query SQLite PRAGMA data_version")
}

pub(crate) fn sqlite_cache_stamp(
    database: &GlobalDatabase,
) -> Result<Option<(PathBuf, SqliteCacheStamp)>> {
    sqlite_cache_stamp_inner(database, true)
}

pub(crate) fn sqlite_cache_stamp_if_warm(
    database: &GlobalDatabase,
) -> Result<Option<(PathBuf, SqliteCacheStamp)>> {
    sqlite_cache_stamp_inner(database, false)
}

fn sqlite_cache_stamp_inner(
    database: &GlobalDatabase,
    open_if_missing: bool,
) -> Result<Option<(PathBuf, SqliteCacheStamp)>> {
    if database.provider() != DatabaseProvider::Sqlite {
        return Ok(None);
    }
    let path = database.sqlite_path()?;
    let canonical = canonicalize_or_absolute(path);
    let Ok(meta) = std::fs::metadata(&canonical) else {
        return Ok(None);
    };
    if !meta.is_file() {
        return Ok(None);
    }

    {
        let mut guard =
            SQLITE_VERSION_SENTINELS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(sentinel) = guard.get_mut(&canonical)
            && sentinel.identity.matches(&meta)
        {
            let data_version = query_data_version(&sentinel.connection)?;
            let db_write_revision = db_write_revision_for_path(&canonical);
            if data_version != sentinel.last_data_version {
                if db_write_revision == sentinel.last_db_write_revision {
                    bump_config_revision();
                }
                sentinel.last_data_version = data_version;
            }
            sentinel.last_db_write_revision = db_write_revision;
            sentinel.last_used = SENTINEL_ACCESS_TICK.fetch_add(1, Ordering::Relaxed);
            return Ok(Some((
                canonical,
                SqliteCacheStamp {
                    sentinel_epoch: sentinel.epoch,
                    data_version,
                    db_write_revision,
                },
            )));
        }
        if !open_if_missing {
            return Ok(None);
        }
    }

    let connection = database.connect_sqlite()?;
    let data_version = query_data_version(&connection)?;
    let identity = FileIdentity::from_metadata(&meta);
    let db_write_revision = db_write_revision_for_path(&canonical);

    let mut guard =
        SQLITE_VERSION_SENTINELS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(sentinel) = guard.get_mut(&canonical)
        && sentinel.identity.matches(&meta)
    {
        let data_version = query_data_version(&sentinel.connection)?;
        let db_write_revision = db_write_revision_for_path(&canonical);
        if data_version != sentinel.last_data_version {
            if db_write_revision == sentinel.last_db_write_revision {
                bump_config_revision();
            }
            sentinel.last_data_version = data_version;
        }
        sentinel.last_db_write_revision = db_write_revision;
        sentinel.last_used = SENTINEL_ACCESS_TICK.fetch_add(1, Ordering::Relaxed);
        return Ok(Some((
            canonical,
            SqliteCacheStamp { sentinel_epoch: sentinel.epoch, data_version, db_write_revision },
        )));
    }

    if !guard.contains_key(&canonical) && guard.len() >= SQLITE_SENTINEL_CACHE_CAPACITY {
        guard.retain(|candidate, _| candidate.exists());
        if guard.len() >= SQLITE_SENTINEL_CACHE_CAPACITY
            && let Some(oldest) =
                guard.iter().min_by_key(|(_, entry)| entry.last_used).map(|(k, _)| k.clone())
        {
            guard.remove(&oldest);
        }
    }

    let epoch = NEXT_SENTINEL_EPOCH.fetch_add(1, Ordering::Relaxed) + 1;
    let tick = SENTINEL_ACCESS_TICK.fetch_add(1, Ordering::Relaxed);
    guard.insert(
        canonical.clone(),
        SqliteVersionSentinel {
            identity,
            connection,
            epoch,
            last_data_version: data_version,
            last_db_write_revision: db_write_revision,
            last_used: tick,
        },
    );
    Ok(Some((
        canonical,
        SqliteCacheStamp { sentinel_epoch: epoch, data_version, db_write_revision },
    )))
}

#[derive(Debug, Clone)]
pub struct SystemConfigStore {
    provider: SystemConfigStoreProvider,
}

#[derive(Debug, Clone)]
enum SystemConfigStoreProvider {
    Sqlite(GlobalDatabase),
    Postgres(PostgresSystemConfigStore),
}

impl SystemConfigStore {
    pub fn new(database: GlobalDatabase) -> Result<Self> {
        let provider = match database.provider() {
            DatabaseProvider::Sqlite => {
                database.initialize_sqlite_schema_once(SYSTEM_CONFIG_SCHEMA_KEY, |connection| {
                    connection
                        .execute_batch(SYSTEM_CONFIGS_SCHEMA)
                        .context("initialize SQLite system configs schema")?;
                    Ok(())
                })?;
                SystemConfigStoreProvider::Sqlite(database)
            }
            DatabaseProvider::Postgres => {
                SystemConfigStoreProvider::Postgres(PostgresSystemConfigStore::new(database)?)
            }
        };
        Ok(Self { provider })
    }

    pub(crate) fn sqlite_database(&self) -> Option<&GlobalDatabase> {
        match &self.provider {
            SystemConfigStoreProvider::Sqlite(database) => Some(database),
            SystemConfigStoreProvider::Postgres(_) => None,
        }
    }

    pub(crate) fn database(&self) -> &GlobalDatabase {
        match &self.provider {
            SystemConfigStoreProvider::Sqlite(database) => database,
            SystemConfigStoreProvider::Postgres(store) => store.database(),
        }
    }

    pub fn get(&self, tenant: &TenantScope) -> Result<Option<String>> {
        let snapshot = match &self.provider {
            SystemConfigStoreProvider::Sqlite(database) => database
                .with_sqlite_connection(|connection| read_sqlite_snapshot(connection, tenant))?,
            SystemConfigStoreProvider::Postgres(store) => store.read_snapshot(tenant)?,
        };
        snapshot.payload()
    }

    pub fn upsert(&self, tenant: &TenantScope, payload_json: &str) -> Result<()> {
        self.edit(tenant, payload_json, |_| Ok(true), None)?;
        Ok(())
    }

    pub(crate) fn compare_and_swap(
        &self,
        tenant: &TenantScope,
        expected: Option<&str>,
        payload_json: &str,
        skeys: Option<&GatewaySkeyReplacement>,
    ) -> Result<bool> {
        self.edit(
            tenant,
            payload_json,
            |snapshot| Ok(snapshot.payload()?.as_deref() == expected),
            skeys,
        )
    }

    fn edit(
        &self,
        tenant: &TenantScope,
        payload_json: &str,
        can_write: impl FnOnce(&ConfigSnapshot) -> Result<bool>,
        skeys: Option<&GatewaySkeyReplacement>,
    ) -> Result<bool> {
        let updated_at_ms = current_timestamp_ms()?;
        let wrote = match &self.provider {
            SystemConfigStoreProvider::Sqlite(database) => database
                .with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    let platform = tenant.platform_id().as_ref();
                    let company = tenant.company_id().as_ref();
                    let snapshot = read_sqlite_snapshot(transaction, tenant)?;
                    if !can_write(&snapshot)? {
                        return Ok(false);
                    }
                    let changes = snapshot.changes(payload_json)?;
                    if changes.initialize {
                        let mut statement = transaction.prepare_cached(INSERT_TENANT)?;
                        statement.execute(params![platform, company])?;
                    }
                    if !changes.upsert.is_empty() {
                        let mut statement = transaction.prepare_cached(UPSERT_SECTION)?;
                        for (key, value) in changes.upsert {
                            statement.execute(params![
                                platform,
                                company,
                                key,
                                value,
                                updated_at_ms
                            ])?;
                        }
                    }
                    if !changes.delete.is_empty() {
                        let mut statement = transaction.prepare_cached(DELETE_SECTION)?;
                        for key in changes.delete {
                            statement.execute(params![platform, company, key])?;
                        }
                    }
                    if let Some(skeys) = skeys {
                        skeys
                            .write_sqlite(transaction, tenant, updated_at_ms)
                            .context("replace tenant gateway skeys")?;
                    }
                    Ok(true)
                })
                .context("write tenant SQLite system config sections")?,
            SystemConfigStoreProvider::Postgres(store) => {
                store.edit(tenant, payload_json, updated_at_ms, can_write, skeys)?
            }
        };
        if wrote {
            bump_config_revision_for_db(self.sqlite_database());
        }
        Ok(wrote)
    }

    pub fn get_project(&self, tenant: &TenantScope, project_path: &str) -> Result<Option<String>> {
        validate_project_path(project_path)?;
        match &self.provider {
            SystemConfigStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "SELECT payload_json
                         FROM project_configs
                         WHERE platform_id = ?1 AND company_id = ?2 AND project_path = ?3",
                    )?;
                    statement
                        .query_row(
                            params![
                                tenant.platform_id().as_ref(),
                                tenant.company_id().as_ref(),
                                project_path,
                            ],
                            |row| row.get(0),
                        )
                        .optional()
                        .context("read tenant SQLite project config")
                })
            }
            SystemConfigStoreProvider::Postgres(store) => store.get_project(tenant, project_path),
        }
    }

    pub fn upsert_project(
        &self,
        tenant: &TenantScope,
        project_path: &str,
        payload_json: &str,
    ) -> Result<()> {
        validate_project_path(project_path)?;
        let updated_at_ms = current_timestamp_ms()?;
        match &self.provider {
            SystemConfigStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "INSERT INTO project_configs (
                             platform_id, company_id, project_path, payload_json, updated_at_ms
                         ) VALUES (?1, ?2, ?3, ?4, ?5)
                         ON CONFLICT (platform_id, company_id, project_path) DO UPDATE SET
                             payload_json = excluded.payload_json,
                             updated_at_ms = excluded.updated_at_ms",
                    )?;
                    statement
                        .execute(params![
                            tenant.platform_id().as_ref(),
                            tenant.company_id().as_ref(),
                            project_path,
                            payload_json,
                            updated_at_ms,
                        ])
                        .context("upsert tenant SQLite project config")?;
                    Ok(())
                })?;
            }
            SystemConfigStoreProvider::Postgres(store) => {
                store.upsert_project(tenant, project_path, payload_json, updated_at_ms)?;
            }
        }
        bump_config_revision_for_db(self.sqlite_database());
        Ok(())
    }
}

fn read_sqlite_snapshot(connection: &Connection, tenant: &TenantScope) -> Result<ConfigSnapshot> {
    let mut statement = connection.prepare_cached(READ_CONFIG)?;
    let rows = statement
        .query_map(params![tenant.platform_id().as_ref(), tenant.company_id().as_ref()], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
    ConfigSnapshot::from_rows(rows).context("read tenant SQLite system config")
}

fn validate_project_path(project_path: &str) -> Result<()> {
    if project_path.trim().is_empty() {
        bail!("project config path must not be empty");
    }
    Ok(())
}

fn current_timestamp_ms() -> Result<i64> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before Unix epoch")?;
    i64::try_from(elapsed.as_millis()).context("system timestamp exceeds database integer range")
}

impl crate::schema::channel_reload::ChannelConfigStore for SystemConfigStore {
    fn get(&self, tenant: &TenantScope) -> Result<Option<String>> {
        SystemConfigStore::get(self, tenant)
    }
    fn get_project(&self, tenant: &TenantScope, project: &str) -> Result<Option<String>> {
        SystemConfigStore::get_project(self, tenant, project)
    }
}

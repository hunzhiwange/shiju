use std::collections::{HashMap, HashSet};
use std::fmt;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, Weak};

use anyhow::{Context, Result};
use rusqlite::{Connection, Transaction, TransactionBehavior};

use super::{BUSY_TIMEOUT, SchemaLockGuard, create_database_file};

#[cfg(any(test, feature = "test-support"))]
const SQLITE_POOL_MAX_IDLE: usize = 8;
#[cfg(not(any(test, feature = "test-support")))]
const SQLITE_POOL_MAX_IDLE: usize = 16;

const PREPARED_STATEMENT_CACHE_CAPACITY: usize = 64;

#[cfg(any(test, feature = "test-support"))]
const CONNECTION_PRAGMAS: &str = "
    PRAGMA synchronous = NORMAL;
    PRAGMA foreign_keys = ON;
    PRAGMA temp_store = MEMORY;
    PRAGMA cache_size = -8000;
";

#[cfg(all(not(any(test, feature = "test-support")), not(windows)))]
const CONNECTION_PRAGMAS: &str = "
    PRAGMA synchronous = NORMAL;
    PRAGMA foreign_keys = ON;
    PRAGMA temp_store = MEMORY;
    PRAGMA cache_size = -64000;
    PRAGMA mmap_size = 268435456;
";

#[cfg(all(not(any(test, feature = "test-support")), windows))]
const CONNECTION_PRAGMAS: &str = "
    PRAGMA synchronous = NORMAL;
    PRAGMA foreign_keys = ON;
    PRAGMA temp_store = MEMORY;
    PRAGMA cache_size = -64000;
    PRAGMA mmap_size = 0;
";

static POOLS_BY_CANONICAL_PATH: LazyLock<Mutex<HashMap<PathBuf, Weak<SqlitePool>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static INITIALIZED_SCHEMAS_BY_PATH: LazyLock<Mutex<HashMap<PathBuf, InitializedSchemas>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileIdentity {
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    #[cfg(not(unix))]
    created: Option<std::time::SystemTime>,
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

#[derive(Debug, Clone)]
struct InitializedSchemas {
    identity: FileIdentity,
    keys: HashSet<&'static str>,
}

struct PoolInner {
    connections: Vec<Connection>,
    generation: u64,
}

pub(super) struct SqlitePool {
    canonical_path: PathBuf,
    pool: Mutex<PoolInner>,
    wal_identity: Mutex<Option<FileIdentity>>,
    schema_init_lock: Mutex<()>,
    initialized_schemas: Mutex<Option<InitializedSchemas>>,
}

impl fmt::Debug for SqlitePool {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SqlitePool")
            .field("canonical_path", &self.canonical_path)
            .finish_non_exhaustive()
    }
}

impl SqlitePool {
    pub(super) fn shared(path: &Path) -> Arc<Self> {
        let canonical_path = canonicalize_or_absolute(path);
        let mut registry =
            POOLS_BY_CANONICAL_PATH.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(existing) = registry.get(&canonical_path).and_then(Weak::upgrade) {
            return existing;
        }
        if registry.len() >= 64 {
            registry.retain(|_, pool| pool.strong_count() > 0);
        }

        let cached_schemas = INITIALIZED_SCHEMAS_BY_PATH
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&canonical_path)
            .cloned();

        let pool = Arc::new(Self {
            canonical_path: canonical_path.clone(),
            pool: Mutex::new(PoolInner { connections: Vec::new(), generation: 0 }),
            wal_identity: Mutex::new(None),
            schema_init_lock: Mutex::new(()),
            initialized_schemas: Mutex::new(cached_schemas),
        });
        registry.insert(canonical_path, Arc::downgrade(&pool));
        pool
    }

    pub(super) fn open_connection(&self, path: &Path) -> Result<Connection> {
        let connection = Connection::open(path)
            .with_context(|| format!("open SQLite global database: {}", path.display()))?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        self.ensure_wal_mode(path, &connection)?;
        connection.execute_batch(CONNECTION_PRAGMAS)?;
        connection.set_prepared_statement_cache_capacity(PREPARED_STATEMENT_CACHE_CAPACITY);
        Ok(connection)
    }

    fn ensure_wal_mode(&self, path: &Path, connection: &Connection) -> Result<()> {
        let mut wal_identity =
            self.wal_identity.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let (Some(recorded), Ok(meta)) = (*wal_identity, std::fs::metadata(path))
            && recorded.matches(&meta)
        {
            return Ok(());
        }

        connection.execute_batch("PRAGMA journal_mode = WAL;")?;
        if let Ok(meta) = std::fs::metadata(path) {
            *wal_identity = Some(FileIdentity::from_metadata(&meta));
        }
        Ok(())
    }

    fn checkout(self: &Arc<Self>, path: &Path) -> Result<PooledSqliteConnection> {
        let (cached, generation) = {
            let mut inner = self.pool.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            (inner.connections.pop(), inner.generation)
        };
        let connection = match cached {
            Some(connection) => connection,
            None => self.open_connection(path)?,
        };
        Ok(PooledSqliteConnection {
            pool: Arc::clone(self),
            connection: Some(connection),
            generation,
        })
    }

    pub(super) fn with_connection<T>(
        self: &Arc<Self>,
        path: &Path,
        operation: impl FnOnce(&Connection) -> Result<T>,
    ) -> Result<T> {
        let pooled = self.checkout(path)?;
        operation(pooled.connection())
    }

    pub(super) fn with_connection_mut<T>(
        self: &Arc<Self>,
        path: &Path,
        operation: impl FnOnce(&mut Connection) -> Result<T>,
    ) -> Result<T> {
        let mut pooled = self.checkout(path)?;
        operation(pooled.connection_mut())
    }

    pub(super) fn with_transaction<T>(
        self: &Arc<Self>,
        path: &Path,
        behavior: TransactionBehavior,
        operation: impl FnOnce(&Transaction<'_>) -> Result<T>,
    ) -> Result<T> {
        self.with_connection_mut(path, |connection| {
            let transaction = connection.transaction_with_behavior(behavior)?;
            let result = operation(&transaction)?;
            transaction.commit()?;
            Ok(result)
        })
    }

    pub(super) fn initialize_schema(
        self: &Arc<Self>,
        path: &Path,
        initialize: impl FnOnce(&Connection) -> Result<()>,
    ) -> Result<()> {
        let _in_process =
            self.schema_init_lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let lock_path = path.with_extension("lock");
        let _guard = SchemaLockGuard::acquire(&lock_path).with_context(|| {
            format!("lock SQLite global database schema: {}", lock_path.display())
        })?;
        self.with_connection(path, initialize)
    }

    pub(super) fn initialize_schema_once(
        self: &Arc<Self>,
        path: &Path,
        schema_key: &'static str,
        initialize: impl FnOnce(&Connection) -> Result<()>,
    ) -> Result<()> {
        if self.is_schema_initialized(path, schema_key) {
            return Ok(());
        }

        let _in_process =
            self.schema_init_lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.is_schema_initialized(path, schema_key) {
            return Ok(());
        }

        if !path.exists() {
            create_database_file(path)?;
        }

        let lock_path = path.with_extension("lock");
        let _guard = SchemaLockGuard::acquire(&lock_path).with_context(|| {
            format!("lock SQLite global database schema: {}", lock_path.display())
        })?;

        self.with_connection(path, initialize)?;
        self.record_schema_initialized(path, schema_key);
        Ok(())
    }

    fn is_schema_initialized(&self, path: &Path, schema_key: &'static str) -> bool {
        let meta = match std::fs::metadata(path) {
            Ok(meta) if meta.is_file() => meta,
            _ => {
                self.invalidate_state();
                return false;
            }
        };

        let mut initialized =
            self.initialized_schemas.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(entry) = initialized.as_ref() else {
            return false;
        };
        if !entry.identity.matches(&meta) {
            *initialized = None;
            drop(initialized);
            self.invalidate_state();
            return false;
        }
        entry.keys.contains(schema_key)
    }

    fn record_schema_initialized(&self, path: &Path, schema_key: &'static str) {
        let Ok(meta) = std::fs::metadata(path) else {
            return;
        };
        let identity = FileIdentity::from_metadata(&meta);

        let snapshot = {
            let mut initialized =
                self.initialized_schemas.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            match initialized.as_mut() {
                Some(entry) if entry.identity.matches(&meta) => {
                    entry.identity.was_non_empty |= identity.was_non_empty;
                    entry.keys.insert(schema_key);
                }
                _ => {
                    let mut keys = HashSet::new();
                    keys.insert(schema_key);
                    *initialized = Some(InitializedSchemas { identity, keys });
                }
            }
            initialized.clone()
        };

        if let Some(snapshot) = snapshot {
            let mut global =
                INITIALIZED_SCHEMAS_BY_PATH.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if global.len() >= 256 {
                global.retain(|candidate, _| candidate.exists());
            }
            global.insert(self.canonical_path.clone(), snapshot);
        }
    }

    fn invalidate_state(&self) {
        *self.initialized_schemas.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        *self.wal_identity.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        {
            let mut inner = self.pool.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            inner.generation = inner.generation.wrapping_add(1);
            inner.connections.clear();
        }
        INITIALIZED_SCHEMAS_BY_PATH
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&self.canonical_path);
    }

    fn release(&self, connection: Connection, generation: u64) {
        if std::thread::panicking() {
            let _ = connection.execute_batch("ROLLBACK;");
            return;
        }
        if !connection.is_autocommit() {
            let _ = connection.execute_batch("ROLLBACK;");
            return;
        }
        if connection.is_busy() {
            return;
        }

        let mut inner = self.pool.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if inner.generation == generation && inner.connections.len() < SQLITE_POOL_MAX_IDLE {
            inner.connections.push(connection);
        }
    }
}

struct PooledSqliteConnection {
    pool: Arc<SqlitePool>,
    connection: Option<Connection>,
    generation: u64,
}

impl PooledSqliteConnection {
    fn connection(&self) -> &Connection {
        self.connection.as_ref().expect("pooled SQLite connection must exist")
    }

    fn connection_mut(&mut self) -> &mut Connection {
        self.connection.as_mut().expect("pooled SQLite connection must exist")
    }
}

impl Drop for PooledSqliteConnection {
    fn drop(&mut self) {
        if let Some(connection) = self.connection.take() {
            self.pool.release(connection, self.generation);
        }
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

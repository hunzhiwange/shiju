use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use agent_config::runtime::Config;
use agent_database::GlobalDatabase;
use agent_database::global_database::config::DatabaseProvider;
use gateway_error::ApiError;
use sha2::{Digest, Sha256};
use vw_api_transport::TenantScope;

use crate::ResolvedEmbeddingConfig;
use crate::store::SqliteKnowledgeStore;

const MAX_CACHED_CORES: usize = 32;
const MAX_CACHED_STORES: usize = 128;
const MAX_CACHED_HOME_MAPPINGS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum DbCacheKey {
    Sqlite(PathBuf),
    Postgres(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct StoreCoreKey {
    db_key: DbCacheKey,
    embedder_fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct TenantStoreKey {
    core: StoreCoreKey,
    platform_id: String,
    company_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct HomeLookupKey {
    home: PathBuf,
    test_root_override: Option<OsString>,
}

struct CachedEntry<T> {
    value: T,
    last_access_seq: u64,
}

#[derive(Default)]
struct RuntimeStoreCache {
    home_to_db: HashMap<HomeLookupKey, DbCacheKey>,
    cores: HashMap<StoreCoreKey, CachedEntry<Arc<SqliteKnowledgeStore>>>,
    stores: HashMap<TenantStoreKey, CachedEntry<Arc<SqliteKnowledgeStore>>>,
    next_seq: u64,
}

impl RuntimeStoreCache {
    fn lookup_by_home(
        &mut self,
        home_key: &HomeLookupKey,
        embedder_fingerprint: &str,
        tenant: &TenantScope,
    ) -> Option<Arc<SqliteKnowledgeStore>> {
        let db_key = self.home_to_db.get(home_key)?.clone();
        self.lookup_by_db_key(&db_key, embedder_fingerprint, tenant)
    }

    fn lookup_by_db_key(
        &mut self,
        db_key: &DbCacheKey,
        embedder_fingerprint: &str,
        tenant: &TenantScope,
    ) -> Option<Arc<SqliteKnowledgeStore>> {
        let core_key = StoreCoreKey {
            db_key: db_key.clone(),
            embedder_fingerprint: embedder_fingerprint.to_owned(),
        };
        let tenant_key = TenantStoreKey {
            core: core_key.clone(),
            platform_id: tenant.platform_id().as_ref().to_owned(),
            company_id: tenant.company_id().as_ref().to_owned(),
        };

        if let Some(entry) = self.stores.get_mut(&tenant_key) {
            self.next_seq = self.next_seq.wrapping_add(1);
            entry.last_access_seq = self.next_seq;
            let store = Arc::clone(&entry.value);
            if let Some(core_entry) = self.cores.get_mut(&core_key) {
                core_entry.last_access_seq = self.next_seq;
            }
            return Some(store);
        }

        if let Some(core_entry) = self.cores.get_mut(&core_key) {
            self.next_seq = self.next_seq.wrapping_add(1);
            core_entry.last_access_seq = self.next_seq;
            let store = Arc::new(core_entry.value.with_tenant(tenant.clone()));
            self.insert_tenant_store(tenant_key, Arc::clone(&store));
            return Some(store);
        }

        None
    }

    fn record_home_mapping(&mut self, home_key: HomeLookupKey, db_key: DbCacheKey) {
        if self.home_to_db.len() >= MAX_CACHED_HOME_MAPPINGS
            && !self.home_to_db.contains_key(&home_key)
        {
            self.home_to_db.clear();
        }
        self.home_to_db.insert(home_key, db_key);
    }

    fn insert(
        &mut self,
        home_key: Option<HomeLookupKey>,
        db_key: DbCacheKey,
        embedder_fingerprint: String,
        tenant: &TenantScope,
        store: Arc<SqliteKnowledgeStore>,
    ) {
        if let Some(home_key) = home_key {
            self.record_home_mapping(home_key, db_key.clone());
        }
        let core_key = StoreCoreKey { db_key, embedder_fingerprint };
        let tenant_key = TenantStoreKey {
            core: core_key.clone(),
            platform_id: tenant.platform_id().as_ref().to_owned(),
            company_id: tenant.company_id().as_ref().to_owned(),
        };
        self.next_seq = self.next_seq.wrapping_add(1);
        if self.cores.len() >= MAX_CACHED_CORES && !self.cores.contains_key(&core_key) {
            if let Some(victim) = self
                .cores
                .iter()
                .min_by_key(|(_, entry)| entry.last_access_seq)
                .map(|(k, _)| k.clone())
            {
                self.cores.remove(&victim);
            }
        }
        self.cores.insert(
            core_key,
            CachedEntry { value: Arc::clone(&store), last_access_seq: self.next_seq },
        );
        self.insert_tenant_store(tenant_key, store);
    }

    fn insert_tenant_store(
        &mut self,
        tenant_key: TenantStoreKey,
        store: Arc<SqliteKnowledgeStore>,
    ) {
        if self.stores.len() >= MAX_CACHED_STORES && !self.stores.contains_key(&tenant_key) {
            if let Some(victim) = self
                .stores
                .iter()
                .min_by_key(|(_, entry)| entry.last_access_seq)
                .map(|(k, _)| k.clone())
            {
                self.stores.remove(&victim);
            }
        }
        self.next_seq = self.next_seq.wrapping_add(1);
        self.stores
            .insert(tenant_key, CachedEntry { value: store, last_access_seq: self.next_seq });
    }
}

static RUNTIME_STORE_CACHE: LazyLock<Mutex<RuntimeStoreCache>> =
    LazyLock::new(|| Mutex::new(RuntimeStoreCache::default()));

fn home_lookup_key(home: &Path) -> HomeLookupKey {
    HomeLookupKey {
        home: home.to_path_buf(),
        test_root_override: std::env::var_os("VW_MODEL_RECOVERY_TEST_ROOT"),
    }
}

fn should_cache_home_mapping(home: &Path, db_key: &DbCacheKey) -> bool {
    match db_key {
        DbCacheKey::Postgres(_) => true,
        DbCacheKey::Sqlite(sqlite_path) => {
            if std::env::var_os("VW_MODEL_RECOVERY_TEST_ROOT").is_some() {
                return true;
            }
            sqlite_path.starts_with(home)
                || std::fs::canonicalize(home)
                    .is_ok_and(|canonical_home| sqlite_path.starts_with(canonical_home))
        }
    }
}

fn compute_embedder_fingerprint(config: &Config, resolved: &ResolvedEmbeddingConfig) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"knowledge-store-v1|");
    hasher.update(resolved.provider.as_bytes());
    hasher.update(b"\0");
    hasher.update(resolved.model.as_bytes());
    hasher.update(b"\0");
    hasher.update((resolved.dimensions as u64).to_le_bytes());
    hasher.update(b"\0");
    if let Some(api_key) = resolved.api_key() {
        hasher.update(b"1:");
        hasher.update(api_key.as_bytes());
    } else {
        hasher.update(b"0:");
    }
    hasher.update(b"\0");
    hasher.update((config.knowledge.vector_weight as f32).to_bits().to_le_bytes());
    hasher.update((config.knowledge.keyword_weight as f32).to_bits().to_le_bytes());
    hasher.update((config.knowledge.embedding_cache_size as u64).to_le_bytes());
    hex::encode(hasher.finalize())
}

fn build_or_get_cached_store(
    config: Config,
    resolved: ResolvedEmbeddingConfig,
    fingerprint: String,
    home_key: HomeLookupKey,
    home: &Path,
    tenant: TenantScope,
) -> Result<Arc<SqliteKnowledgeStore>, ApiError> {
    let database = GlobalDatabase::for_home(home).map_err(|error| {
        ApiError::internal(format!("initialize global knowledge database failed: {error}"))
    })?;
    let db_key = match database.provider() {
        DatabaseProvider::Sqlite => {
            let sqlite_path = database.sqlite_path().map_err(|error| {
                ApiError::internal(format!("resolve global knowledge sqlite path failed: {error}"))
            })?;
            let canonical =
                std::fs::canonicalize(sqlite_path).unwrap_or_else(|_| sqlite_path.to_path_buf());
            DbCacheKey::Sqlite(canonical)
        }
        DatabaseProvider::Postgres => {
            let canonical = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
            DbCacheKey::Postgres(canonical)
        }
    };
    let cache_home_key = should_cache_home_mapping(home, &db_key).then_some(home_key);

    if let Some(cached) = RUNTIME_STORE_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .lookup_by_db_key(&db_key, &fingerprint, &tenant)
    {
        if let Some(home_key) = cache_home_key {
            RUNTIME_STORE_CACHE
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .record_home_mapping(home_key, db_key);
        }
        return Ok(cached);
    }

    let embedder: Arc<dyn crate::embeddings::EmbeddingProvider> =
        Arc::from(crate::embeddings::create_embedding_provider(
            &resolved.provider,
            resolved.api_key(),
            &resolved.model,
            resolved.dimensions,
        ));
    let embedding_model = (embedder.dimensions() > 0).then_some(resolved.model);
    let store = Arc::new(SqliteKnowledgeStore::with_embedder(
        database,
        tenant.clone(),
        embedder,
        embedding_model,
        config.knowledge.vector_weight as f32,
        config.knowledge.keyword_weight as f32,
        config.knowledge.embedding_cache_size,
    )?);

    let mut cache = RUNTIME_STORE_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(existing) = cache.lookup_by_db_key(&db_key, &fingerprint, &tenant) {
        if let Some(home_key) = cache_home_key {
            cache.record_home_mapping(home_key, db_key);
        }
        return Ok(existing);
    }
    cache.insert(cache_home_key, db_key, fingerprint, &tenant, Arc::clone(&store));
    Ok(store)
}

pub fn cached_knowledge_store_from_config(
    config: Config,
    home: &Path,
    tenant: TenantScope,
) -> Result<Arc<SqliteKnowledgeStore>, ApiError> {
    let resolved = crate::resolve_embedding_config(
        &config.knowledge,
        &config.embedding_routes,
        config.api_key.as_deref(),
    );
    let fingerprint = compute_embedder_fingerprint(&config, &resolved);
    let home_key = home_lookup_key(home);
    if let Some(cached) = RUNTIME_STORE_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .lookup_by_home(&home_key, &fingerprint, &tenant)
    {
        return Ok(cached);
    }

    build_or_get_cached_store(config, resolved, fingerprint, home_key, home, tenant)
}

pub async fn cached_knowledge_store_from_config_async(
    config: Config,
    home: &Path,
    tenant: TenantScope,
) -> Result<Arc<SqliteKnowledgeStore>, ApiError> {
    let resolved = crate::resolve_embedding_config(
        &config.knowledge,
        &config.embedding_routes,
        config.api_key.as_deref(),
    );
    let fingerprint = compute_embedder_fingerprint(&config, &resolved);
    let home_key = home_lookup_key(home);
    if let Some(cached) = RUNTIME_STORE_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .lookup_by_home(&home_key, &fingerprint, &tenant)
    {
        return Ok(cached);
    }

    let home_buf = home.to_path_buf();
    tokio::task::spawn_blocking(move || {
        build_or_get_cached_store(config, resolved, fingerprint, home_key, &home_buf, tenant)
    })
    .await
    .map_err(|error| {
        ApiError::internal(format!("initialize knowledge store task failed: {error}"))
    })?
}

pub fn knowledge_store_from_config(
    config: Config,
    home: &Path,
    tenant: TenantScope,
) -> Result<SqliteKnowledgeStore, ApiError> {
    cached_knowledge_store_from_config(config, home, tenant).map(|store| (*store).clone())
}

use crate::{
    Memory, MemoryBackendKind, ResponseCache, classify_memory_backend,
    create_memory_with_builders, effective_memory_backend_name,
    embeddings, hygiene,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::{SqliteMemory, snapshot};
#[cfg(feature = "memory-postgres")]
use crate::PostgresMemory;
use agent_config::runtime_schema::{EmbeddingRouteConfig, MemoryConfig, StorageProviderConfig};
#[cfg(feature = "memory-postgres")]
use anyhow::Context;
use std::{path::Path, sync::Arc};

pub fn is_assistant_autosave_key(key: &str) -> bool {
    let normalized = key.trim().to_ascii_lowercase();
    normalized == "assistant_resp" || normalized.starts_with("assistant_resp_")
}

#[derive(Clone, PartialEq, Eq)]
pub struct ResolvedEmbeddingConfig {
    pub provider: String,
    pub model: String,
    pub dimensions: usize,
    api_key: Option<String>,
}

impl std::fmt::Debug for ResolvedEmbeddingConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResolvedEmbeddingConfig")
            .field("provider", &self.provider)
            .field("model", &self.model)
            .field("dimensions", &self.dimensions)
            .finish_non_exhaustive()
    }
}

impl ResolvedEmbeddingConfig {
    pub fn api_key_configured(&self) -> bool {
        self.api_key.as_deref().map(str::trim).is_some_and(|value| !value.is_empty())
    }

    pub fn api_key(&self) -> Option<&str> {
        self.api_key.as_deref().map(str::trim).filter(|value| !value.is_empty())
    }

    pub fn set_api_key(&mut self, api_key: Option<String>) {
        self.api_key = api_key.and_then(|value| {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        });
    }
}

pub fn resolve_embedding_config(
    config: &MemoryConfig,
    embedding_routes: &[EmbeddingRouteConfig],
    api_key: Option<&str>,
) -> ResolvedEmbeddingConfig {
    let fallback_api_key =
        api_key.map(str::trim).filter(|value| !value.is_empty()).map(str::to_string);

    let fallback = ResolvedEmbeddingConfig {
        provider: config.embedding_provider.trim().to_string(),
        model: config.embedding_model.trim().to_string(),
        dimensions: config.embedding_dimensions,
        api_key: fallback_api_key.clone(),
    };

    let Some(hint) = config
        .embedding_model
        .strip_prefix("hint:")
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return fallback;
    };

    let Some(route) = embedding_routes.iter().find(|route| route.hint.trim() == hint) else {
        tracing::warn!(
            hint,
            "Unknown embedding route hint; falling back to [memory] embedding settings"
        );
        return fallback;
    };

    let provider = route.provider.trim();
    let model = route.model.trim();
    let dimensions = route.dimensions.unwrap_or(config.embedding_dimensions);

    if provider.is_empty() || model.is_empty() || dimensions == 0 {
        tracing::warn!(
            hint,
            "Invalid embedding route configuration; falling back to [memory] embedding settings"
        );
        return fallback;
    }

    let routed_api_key = route
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|value: &&str| !value.is_empty())
        .map(|value| value.to_string());

    ResolvedEmbeddingConfig {
        provider: provider.to_string(),
        model: model.to_string(),
        dimensions,
        api_key: routed_api_key.or(fallback_api_key),
    }
}

pub fn create_embedding_provider_with_routes(
    config: &MemoryConfig,
    embedding_routes: &[EmbeddingRouteConfig],
    api_key: Option<&str>,
) -> (Arc<dyn embeddings::EmbeddingProvider>, ResolvedEmbeddingConfig) {
    let resolved = resolve_embedding_config(config, embedding_routes, api_key);
    let embedder: Arc<dyn embeddings::EmbeddingProvider> =
        Arc::from(embeddings::create_embedding_provider(
            &resolved.provider,
            resolved.api_key.as_deref(),
            &resolved.model,
            resolved.dimensions,
        ));
    (embedder, resolved)
}

pub fn create_memory(
    config: &MemoryConfig,
    workspace_dir: &Path,
    api_key: Option<&str>,
) -> anyhow::Result<Box<dyn Memory>> {
    create_memory_with_storage_and_routes(config, &[], None, workspace_dir, api_key)
}

pub fn create_memory_with_storage(
    config: &MemoryConfig,
    storage_provider: Option<&StorageProviderConfig>,
    workspace_dir: &Path,
    api_key: Option<&str>,
) -> anyhow::Result<Box<dyn Memory>> {
    create_memory_with_storage_and_routes(config, &[], storage_provider, workspace_dir, api_key)
}

pub fn create_memory_with_storage_and_routes(
    config: &MemoryConfig,
    embedding_routes: &[EmbeddingRouteConfig],
    storage_provider: Option<&StorageProviderConfig>,
    workspace_dir: &Path,
    api_key: Option<&str>,
) -> anyhow::Result<Box<dyn Memory>> {
    let backend_name = effective_memory_backend_name(&config.backend, storage_provider);
    let backend_kind = classify_memory_backend(&backend_name);
    anyhow::ensure!(backend_kind != MemoryBackendKind::Unknown, "Unsupported memory backend");
    let resolved_embedding = resolve_embedding_config(config, embedding_routes, api_key);

    if let Err(e) = hygiene::run_if_due(config, workspace_dir) {
        tracing::warn!("memory hygiene skipped: {e}");
    }

    #[cfg(not(target_arch = "wasm32"))]
    if config.snapshot_enabled
        && config.snapshot_on_hygiene
        && backend_kind == MemoryBackendKind::Sqlite
        && let Err(e) = snapshot::export_snapshot(workspace_dir) {
            tracing::warn!("memory snapshot skipped: {e}");
        }

    #[cfg(not(target_arch = "wasm32"))]
    if config.auto_hydrate
        && backend_kind == MemoryBackendKind::Sqlite
        && snapshot::should_hydrate(workspace_dir)
    {
        tracing::info!("🧬 Cold boot detected — hydrating from MEMORY_SNAPSHOT.md");
        match snapshot::hydrate_from_snapshot(workspace_dir) {
            Ok(count) => {
                if count > 0 {
                    tracing::info!("🧬 Hydrated {count} core memories from snapshot");
                }
            }
            Err(e) => {
                tracing::warn!("memory hydration failed: {e}");
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn build_sqlite_memory(
        config: &MemoryConfig,
        workspace_dir: &Path,
        resolved_embedding: &ResolvedEmbeddingConfig,
    ) -> anyhow::Result<SqliteMemory> {
        let embedder: Arc<dyn embeddings::EmbeddingProvider> =
            Arc::from(embeddings::create_embedding_provider(
                &resolved_embedding.provider,
                resolved_embedding.api_key.as_deref(),
                &resolved_embedding.model,
                resolved_embedding.dimensions,
            ));

        #[allow(clippy::cast_possible_truncation)]
        let mem = SqliteMemory::with_embedder(
            workspace_dir,
            embedder,
            config.vector_weight as f32,
            config.keyword_weight as f32,
            config.embedding_cache_size,
            config.sqlite_open_timeout_secs,
        )?;
        Ok(mem)
    }

    #[cfg(not(target_arch = "wasm32"))]
    let sqlite_builder = || build_sqlite_memory(config, workspace_dir, &resolved_embedding);
    #[cfg(target_arch = "wasm32")]
    let sqlite_builder = || Ok(());

    create_memory_with_builders(
        &backend_name,
        workspace_dir,
        sqlite_builder,
        || build_postgres_memory(storage_provider),
        "",
    )
}

#[cfg(feature = "memory-postgres")]
fn build_postgres_memory(
    storage_provider: Option<&StorageProviderConfig>,
) -> anyhow::Result<Box<dyn Memory>> {
    let storage_provider = storage_provider
        .context("memory backend 'postgres' requires [storage.provider.config] settings")?;
    let db_url = storage_provider
        .db_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .context(
            "memory backend 'postgres' requires [storage.provider.config].db_url (or dbURL)",
        )?;

    let memory = PostgresMemory::new(
        db_url,
        &storage_provider.schema,
        &storage_provider.table,
        storage_provider.connect_timeout_secs,
        storage_provider.tls,
    )?;
    Ok(Box::new(memory))
}

#[cfg(not(feature = "memory-postgres"))]
fn build_postgres_memory(
    _storage_provider: Option<&StorageProviderConfig>,
) -> anyhow::Result<Box<dyn Memory>> {
    anyhow::bail!(
        "memory backend 'postgres' requested but this build was compiled without `memory-postgres`; rebuild with `--features memory-postgres`"
    );
}

#[cfg(not(target_arch = "wasm32"))]
pub const MEMORY_INITIALIZATION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

#[cfg(not(target_arch = "wasm32"))]
pub async fn validate_memory_config_change(
    current: &agent_config::runtime::Config,
    next: &agent_config::runtime::Config,
    storage_edit: bool,
) -> Result<(), &'static str> {
    let storage = &next.storage.provider.config;
    let backend = classify_memory_backend(&effective_memory_backend_name(&next.memory.backend, Some(storage)));
    let previous = classify_memory_backend(&effective_memory_backend_name(
        &current.memory.backend,
        Some(&current.storage.provider.config),
    ));
    let changed = backend != previous;

    match backend {
        MemoryBackendKind::Unknown if storage_edit || changed => Err("Unsupported memory backend"),
        MemoryBackendKind::Postgres
            if storage_edit || changed || storage != &current.storage.provider.config =>
        {
            if !cfg!(feature = "memory-postgres") {
                return Err("This gateway build does not support the selected memory database.");
            }
            if storage.db_url.as_deref().is_none_or(|url| url.trim().is_empty()) {
                return Err("Enter the connection URL for the selected memory database.");
            }

            let storage = storage.clone();
            let initialize = tokio::task::spawn_blocking(move || build_postgres_memory(Some(&storage)));
            match tokio::time::timeout(MEMORY_INITIALIZATION_TIMEOUT, initialize).await {
                Ok(Ok(Ok(_))) => Ok(()),
                Ok(_) => Err("Could not initialize the memory database. Check the URL, credentials, TLS, schema, and table."),
                Err(_) => Err("The memory database connection check timed out."),
            }
        }
        _ => Ok(()),
    }
}

pub fn create_response_cache(config: &MemoryConfig, workspace_dir: &Path) -> Option<ResponseCache> {
    if !config.response_cache_enabled {
        return None;
    }

    match ResponseCache::new(
        workspace_dir,
        config.response_cache_ttl_minutes,
        config.response_cache_max_entries,
    ) {
        Ok(cache) => {
            tracing::info!(
                "💾 Response cache enabled (TTL: {}min, max: {} entries)",
                config.response_cache_ttl_minutes,
                config.response_cache_max_entries
            );
            Some(cache)
        }
        Err(e) => {
            tracing::warn!("Response cache disabled due to error: {e}");
            None
        }
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;

//! 记忆后端组合、嵌入与命令行服务。

pub mod backend;
pub mod chunker;
pub mod cli;
pub mod embeddings;
pub mod hygiene;
pub mod markdown;
pub mod none;
pub mod paths;
pub mod response_cache;
#[cfg(not(target_arch = "wasm32"))]
pub mod snapshot;
#[cfg(not(target_arch = "wasm32"))]
pub mod sqlite;
pub mod vector;
mod factory;
pub use factory::*;
pub use response_cache::ResponseCache;
#[cfg(feature = "memory-postgres")]
pub mod postgres;

pub use memory_types::memory::traits;
pub use traits::{Memory, MemoryCategory, MemoryEntry};
pub use backend::*;
pub use markdown::MarkdownMemory;
pub use none::NoneMemory;
#[cfg(not(target_arch = "wasm32"))]
pub use memory_sqlite::memory::sqlite::SqliteMemory;
#[cfg(feature = "memory-postgres")]
pub use postgres::PostgresMemory;

use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
pub fn create_memory_with_builders<F, G>(
    backend_name: &str,
    workspace_dir: &Path,
    mut sqlite_builder: F,
    mut postgres_builder: G,
    unknown_context: &str,
) -> anyhow::Result<Box<dyn Memory>>
where
    F: FnMut() -> anyhow::Result<SqliteMemory>,
    G: FnMut() -> anyhow::Result<Box<dyn Memory>>,
{
    match classify_memory_backend(backend_name) {
        MemoryBackendKind::Sqlite => Ok(Box::new(sqlite_builder()?)),
        MemoryBackendKind::Postgres => postgres_builder(),
        MemoryBackendKind::Markdown => {
            Ok(Box::new(MarkdownMemory::new(workspace_dir)))
        }
        MemoryBackendKind::None => Ok(Box::new(NoneMemory::new())),
        MemoryBackendKind::Unknown => {
            anyhow::bail!("Unsupported memory backend{unknown_context}")
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub fn create_memory_with_builders<F, G>(
    backend_name: &str,
    workspace_dir: &Path,
    mut _sqlite_builder: F,
    mut postgres_builder: G,
    unknown_context: &str,
) -> anyhow::Result<Box<dyn Memory>>
where
    F: FnMut() -> anyhow::Result<()>,
    G: FnMut() -> anyhow::Result<Box<dyn Memory>>,
{
    match classify_memory_backend(backend_name) {
        MemoryBackendKind::Sqlite => {
            anyhow::bail!("SQLite memory backend is not supported on WASM")
        }
        MemoryBackendKind::Postgres => postgres_builder(),
        MemoryBackendKind::Markdown => {
            // WASM 环境支持 Markdown 后端
            Ok(Box::new(MarkdownMemory::new(workspace_dir)))
        }
        MemoryBackendKind::None => Ok(Box::new(NoneMemory::new())),
        MemoryBackendKind::Unknown => {
            anyhow::bail!("Unsupported memory backend{unknown_context}")
        }
    }
}

pub use agent_config::runtime_schema::memory::effective_memory_backend_name;

#[cfg(not(target_arch = "wasm32"))]
pub fn create_memory_for_migration(
    backend: &str,
    workspace_dir: &Path,
) -> anyhow::Result<Box<dyn Memory>> {
    let backend = effective_memory_backend_name(backend, None);
    // "none" 后端禁用持久化，无法进行迁移
    if matches!(classify_memory_backend(&backend), MemoryBackendKind::None) {
        anyhow::bail!(
            "memory backend 'none' disables persistence; choose sqlite or markdown before migration"
        );
    }

    // PostgreSQL 不支持直接迁移
    if classify_memory_backend(&backend) == MemoryBackendKind::Postgres {
        anyhow::bail!(
            "memory migration for the 'postgres' backend is unsupported; migrate with sqlite or markdown first"
        );
    }

    create_memory_with_builders(
        &backend,
        workspace_dir,
        || SqliteMemory::new(workspace_dir),
        || anyhow::bail!("postgres backend is not available in migration context"),
        " during migration",
    )
}

#[cfg(target_arch = "wasm32")]
pub fn create_memory_for_migration(
    _backend: &str,
    _workspace_dir: &Path,
) -> anyhow::Result<Box<dyn Memory>> {
    anyhow::bail!("Memory migration is not supported on WASM")
}

use super::SqliteMemory;
use crate::memory::embeddings::{EmbeddingProvider, NoopEmbedding};
use project_storage_paths::paths;
use std::path::Path;
use std::sync::Arc;

impl SqliteMemory {
    pub fn new(workspace_dir: &Path) -> anyhow::Result<Self> {
        Self::with_embedder(workspace_dir, Arc::new(NoopEmbedding), 0.7, 0.3, 10_000, None)
    }

    pub fn with_embedder(
        workspace_dir: &Path,
        embedder: Arc<dyn EmbeddingProvider>,
        vector_weight: f32,
        keyword_weight: f32,
        cache_max: usize,
        open_timeout_secs: Option<u64>,
    ) -> anyhow::Result<Self> {
        let storage_dir = paths::project_data_dir(workspace_dir)?;
        let db_path = storage_dir.join("memory").join("brain.db");

        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(parent) = db_path.parent() {
                std::fs::create_dir_all(parent)?;
            }

            let conn = Self::open_connection(&db_path, open_timeout_secs)?;
            conn.execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA synchronous  = NORMAL;
                 PRAGMA mmap_size    = 8388608;
                 PRAGMA cache_size   = -2000;
                 PRAGMA temp_store   = MEMORY;",
            )?;
            Self::init_schema(&conn)?;

            Ok(Self {
                conn: std::sync::Arc::new(parking_lot::Mutex::new(conn)),
                #[cfg(test)]
                db_path,
                embedder,
                vector_weight,
                keyword_weight,
                cache_max,
            })
        }

        #[cfg(target_arch = "wasm32")]
        {
            let _ = open_timeout_secs;
            Ok(Self { #[cfg(test)] db_path, embedder, vector_weight, keyword_weight, cache_max })
        }
    }
}

#[cfg(test)]
#[path = "construct_tests.rs"]
mod construct_tests;

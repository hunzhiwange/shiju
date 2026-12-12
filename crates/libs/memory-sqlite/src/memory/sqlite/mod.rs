mod construct;
#[cfg(not(target_arch = "wasm32"))]
mod db;
#[cfg(not(target_arch = "wasm32"))]
mod embedding_cache;
#[cfg(not(target_arch = "wasm32"))]
mod helpers;
#[cfg(not(target_arch = "wasm32"))]
mod memory_impl;
#[cfg(not(target_arch = "wasm32"))]
mod search;
mod wasm;

use super::embeddings::EmbeddingProvider;
#[cfg(not(target_arch = "wasm32"))]
use parking_lot::Mutex;
#[cfg(not(target_arch = "wasm32"))]
use rusqlite::Connection;
#[cfg(test)]
use std::path::PathBuf;
use std::sync::Arc;

const SQLITE_OPEN_TIMEOUT_CAP_SECS: u64 = 300;

pub struct SqliteMemory {
    #[cfg(not(target_arch = "wasm32"))]
    conn: Arc<Mutex<Connection>>,
    #[cfg(test)]
    db_path: PathBuf,
    embedder: Arc<dyn EmbeddingProvider>,
    vector_weight: f32,
    keyword_weight: f32,
    cache_max: usize,
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;

#[cfg(not(target_arch = "wasm32"))]
pub mod sqlite;

pub use memory_types::memory::{MemoryCategory, embeddings, traits};

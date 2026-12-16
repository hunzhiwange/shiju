pub mod chunker;
pub mod fusion;
pub mod import;

#[cfg(not(target_arch = "wasm32"))]
pub mod chat;
#[cfg(not(target_arch = "wasm32"))]
pub mod store;
#[cfg(not(target_arch = "wasm32"))]
pub mod runtime_store;
#[cfg(not(target_arch = "wasm32"))]
mod import_error;

#[cfg(test)]
mod import_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

#[cfg(not(target_arch = "wasm32"))]
pub mod embeddings;

#[cfg(not(target_arch = "wasm32"))]
mod embedding_config;

#[cfg(not(target_arch = "wasm32"))]
pub use embedding_config::*;

#[cfg(not(target_arch = "wasm32"))]
mod vector;

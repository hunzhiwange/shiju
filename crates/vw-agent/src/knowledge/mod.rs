#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use agent_knowledge::import;

pub use agent_knowledge::store::SqliteKnowledgeStore;

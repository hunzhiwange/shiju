pub use gateway_knowledge::{knowledge_db_path, knowledge_store};

pub fn router<S: Clone + Send + Sync + 'static>() -> axum::Router<S> {
    crate::provider::provider::ensure_host();
    gateway_knowledge::router()
}

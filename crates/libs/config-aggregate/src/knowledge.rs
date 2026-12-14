use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct KnowledgeConfig {
    pub embedding_provider: String,
    pub embedding_model: String,
    pub embedding_dimensions: usize,
    pub vector_weight: f64,
    pub keyword_weight: f64,
    pub embedding_cache_size: usize,
}

impl Default for KnowledgeConfig {
    fn default() -> Self {
        Self {
            embedding_provider: "none".into(),
            embedding_model: "text-embedding-3-small".into(),
            embedding_dimensions: 1536,
            vector_weight: 0.7,
            keyword_weight: 0.3,
            embedding_cache_size: 10_000,
        }
    }
}

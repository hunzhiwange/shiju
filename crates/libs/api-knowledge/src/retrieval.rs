use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;
use crate::defaults::{
    default_chunk_type, default_enabled, default_match_type, default_top_k, is_false,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeRetrievalMode {
    FullText,
    Vector,
    Hybrid,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeChunkType {
    #[default]
    Text,
    ParentText,
    Qa,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeMatchType {
    #[default]
    FullText,
    Vector,
    Hybrid,
    Parent,
    Nearby,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnowledgeCapabilitiesDto {
    #[serde(default = "default_enabled")]
    pub full_text: bool,
    #[serde(default)]
    pub vector: bool,
    #[serde(default)]
    pub hybrid: bool,
    #[serde(default)]
    pub rerank: bool,
}

impl Default for KnowledgeCapabilitiesDto {
    fn default() -> Self {
        Self { full_text: true, vector: false, hybrid: false, rerank: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnowledgeChunkDto {
    pub id: String,
    pub dataset_id: String,
    pub document_id: String,
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub metadata: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyword_score: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vector_score: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fusion_score: Option<f32>,

    #[serde(default)]
    pub ordinal: usize,
    #[serde(default = "default_chunk_type")]
    pub chunk_type: KnowledgeChunkType,
    #[serde(default)]
    pub start_at: usize,
    #[serde(default)]
    pub end_at: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_chunk_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_chunk_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_chunk_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched_content: Option<String>,
    #[serde(default = "default_match_type")]
    pub match_type: KnowledgeMatchType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnowledgeRetrieveRequest {
    pub query: String,
    #[serde(default)]
    pub dataset_ids: Vec<String>,
    #[serde(default = "default_top_k")]
    pub top_k: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score_threshold: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_filter: Option<Value>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub include_context: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnowledgeRetrieveResponse {
    #[serde(default)]
    pub chunks: Vec<KnowledgeChunkDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnowledgeRuntimeStatus {
    pub full_text: bool,
    pub vector: bool,
    pub hybrid: bool,
    pub rerank: bool,
    #[serde(default)]
    pub notes: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnowledgeEmbeddingStatusDto {
    pub provider_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route_hint: Option<String>,
    pub model: String,
    pub dimensions: usize,
    pub api_key_configured: bool,
    pub vector_available: bool,
    pub hybrid_available: bool,
    #[serde(default)]
    pub retrieval_modes: Vec<KnowledgeRetrievalMode>,
    #[serde(default)]
    pub notes: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnowledgeEmbeddingPresetDto {
    pub id: String,
    pub label: String,
    pub provider_id: String,
    pub model: String,
    pub dimensions: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint_url: Option<String>,
    #[serde(default)]
    pub api_key_env_vars: Vec<String>,
    pub description: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct KnowledgeEmbeddingTestRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimensions: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_override: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_text: Option<String>,
}

impl fmt::Debug for KnowledgeEmbeddingTestRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let api_key_override = self.api_key_override.as_ref().map(|_| "[REDACTED]");
        formatter
            .debug_struct("KnowledgeEmbeddingTestRequest")
            .field("provider_id", &self.provider_id)
            .field("model", &self.model)
            .field("dimensions", &self.dimensions)
            .field("api_key_override", &api_key_override)
            .field("sample_text", &self.sample_text)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnowledgeEmbeddingTestResponse {
    pub ok: bool,
    pub provider_id: String,
    pub model: String,
    pub configured_dimensions: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_dimensions: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u64>,
    pub message: String,
}

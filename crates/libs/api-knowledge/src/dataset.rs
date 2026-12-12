use serde::{Deserialize, Serialize};
use crate::defaults::{
    default_capabilities, default_chunking_mode, default_indexing_mode, default_keyword_count,
    default_retrieval_mode, default_score_threshold, default_top_k,
};
use crate::{KnowledgeCapabilitiesDto, KnowledgeRetrievalMode};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeIndexingMode {
    Economy,
    HighQuality,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeChunkingMode {
    General,
    ParentChild,
    Qa,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnowledgeDatasetDto {
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(default = "default_capabilities")]
    pub capabilities: KnowledgeCapabilitiesDto,
    #[serde(default = "default_chunking_mode")]
    pub chunking_mode: KnowledgeChunkingMode,
    #[serde(default = "default_indexing_mode")]
    pub indexing_mode: KnowledgeIndexingMode,
    #[serde(default = "default_retrieval_mode")]
    pub retrieval_mode: KnowledgeRetrievalMode,
    #[serde(default = "default_keyword_count")]
    pub keyword_count: usize,
    #[serde(default = "default_top_k")]
    pub top_k: usize,
    #[serde(default)]
    pub score_threshold_enabled: bool,
    #[serde(default = "default_score_threshold")]
    pub score_threshold: f64,
    #[serde(default)]
    pub rerank_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rerank_model: Option<String>,
    pub document_count: u64,
    pub chunk_count: u64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnowledgeDatasetCreateRequest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_chunking_mode")]
    pub chunking_mode: KnowledgeChunkingMode,
    #[serde(default = "default_indexing_mode")]
    pub indexing_mode: KnowledgeIndexingMode,
    #[serde(default = "default_retrieval_mode")]
    pub retrieval_mode: KnowledgeRetrievalMode,
    #[serde(default = "default_keyword_count")]
    pub keyword_count: usize,
    #[serde(default = "default_top_k")]
    pub top_k: usize,
    #[serde(default)]
    pub score_threshold_enabled: bool,
    #[serde(default = "default_score_threshold")]
    pub score_threshold: f64,
    #[serde(default)]
    pub rerank_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rerank_model: Option<String>,
}

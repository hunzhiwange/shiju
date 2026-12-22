//! Chat callers supply the trusted session selection, never model-provided scope.
use crate::store::SqliteKnowledgeStore;
use gateway_error::ApiError;
use vw_api_knowledge::{KnowledgeRetrieveRequest, KnowledgeRetrieveResponse};

/// Offsets count Unicode scalar values within this chunk.
pub struct ChatChunkPage {
    pub dataset_id: String,
    pub document_id: String,
    pub chunk_id: String,
    pub title: String,
    pub content: String,
    pub offset: usize,
    pub next_offset: Option<usize>,
}

pub async fn read_chunk(
    store: &SqliteKnowledgeStore,
    selected: &[String],
    dataset_id: &str,
    document_id: &str,
    chunk_id: &str,
    offset: usize,
    limit: usize,
) -> Result<ChatChunkPage, ApiError> {
    if !selected.iter().any(|id| id == dataset_id) {
        return Err(ApiError::not_found("knowledge chunk outside chat selection"));
    }
    if limit == 0 {
        return Err(ApiError::bad_request("knowledge read limit must be positive"));
    }
    let (title, text) = store
        .load_chat_chunk(selected.to_vec(), dataset_id.into(), document_id.into(), chunk_id.into())
        .await?;
    let mut chars = text.chars().skip(offset);
    let content: String = chars.by_ref().take(limit).collect();
    let next_offset = chars.next().map(|_| offset + limit);
    Ok(ChatChunkPage {
        dataset_id: dataset_id.into(),
        document_id: document_id.into(),
        chunk_id: chunk_id.into(),
        title,
        content,
        offset,
        next_offset,
    })
}

/// The store validates every dataset before embedding and ranks unique chunks
/// across the entire selection in one pass. An empty selection must never reach its all-datasets fallback.
pub async fn retrieve(
    store: &SqliteKnowledgeStore,
    request: KnowledgeRetrieveRequest,
) -> Result<KnowledgeRetrieveResponse, ApiError> {
    if request.dataset_ids.is_empty() {
        return Ok(KnowledgeRetrieveResponse { chunks: Vec::new() });
    }
    let first = store.retrieve(request.clone()).await?;
    if !first.chunks.is_empty() {
        return Ok(first);
    }
    // One bounded retry, with the same selection, metadata and threshold.
    let query = request
        .query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|term| {
            !term.is_empty()
                && !matches!(
                    term.to_ascii_lowercase().as_str(),
                    "what"
                        | "how"
                        | "does"
                        | "the"
                        | "are"
                        | "please"
                        | "can"
                        | "you"
                        | "is"
                        | "do"
                )
        })
        .map(|term| {
            term.trim_start_matches("请问").trim_start_matches("如何").trim_end_matches('吗')
        })
        .filter(|term| !term.is_empty())
        .take(16)
        .collect::<Vec<_>>()
        .join(" ");
    if query.is_empty() || query == request.query.trim() {
        return Ok(first);
    }
    store.retrieve(KnowledgeRetrieveRequest { query, ..request }).await
}

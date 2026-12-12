#![cfg(not(target_arch = "wasm32"))]

use gateway_types::AppState;
use memory_types::memory::MemoryCategory;
use serde::Deserialize;

pub trait MemoryAuth {
    fn require_auth<S, C, H>(state: &AppState<S, C, H>, headers: &axum::http::HeaderMap)
        -> Result<(), (axum::http::StatusCode, axum::Json<serde_json::Value>)>;
}

#[derive(Deserialize)]
pub struct MemoryQuery {
    pub query: Option<String>,

    pub category: Option<String>,
}

#[derive(Deserialize)]
pub struct MemoryStoreBody {
    pub key: String,

    pub content: String,

    pub category: Option<String>,
}

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json as JsonResponse},
};

pub async fn handle_api_memory_list<A: MemoryAuth, S, C, H>(
    State(state): State<AppState<S, C, H>>,
    headers: HeaderMap,
    Query(params): Query<MemoryQuery>,
) -> impl IntoResponse {
    if let Err(e) = A::require_auth(&state, &headers) {
        return e.into_response();
    }

    if let Some(ref query) = params.query {
        match state.mem.recall(query, 50, None).await {
            Ok(entries) => JsonResponse(serde_json::json!({"entries": entries})).into_response(),
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                JsonResponse(serde_json::json!({"error": format!("Memory recall failed: {e}")})),
            )
                .into_response(),
        }
    } else {
        let category = params.category.as_deref().map(|cat| match cat {
            "core" => MemoryCategory::Core,
            "daily" => MemoryCategory::Daily,
            "conversation" => MemoryCategory::Conversation,
            other => MemoryCategory::Custom(other.to_string()),
        });

        match state.mem.list(category.as_ref(), None).await {
            Ok(entries) => JsonResponse(serde_json::json!({"entries": entries})).into_response(),
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                JsonResponse(serde_json::json!({"error": format!("Memory list failed: {e}")})),
            )
                .into_response(),
        }
    }
}

pub async fn handle_api_memory_store<A: MemoryAuth, S, C, H>(
    State(state): State<AppState<S, C, H>>,
    headers: HeaderMap,
    JsonResponse(body): JsonResponse<MemoryStoreBody>,
) -> impl IntoResponse {
    if let Err(e) = A::require_auth(&state, &headers) {
        return e.into_response();
    }

    let category = body
        .category
        .as_deref()
        .map(|cat| match cat {
            "core" => MemoryCategory::Core,
            "daily" => MemoryCategory::Daily,
            "conversation" => MemoryCategory::Conversation,
            other => MemoryCategory::Custom(other.to_string()),
        })
        .unwrap_or(MemoryCategory::Core);

    match state.mem.store(&body.key, &body.content, category, None).await {
        Ok(()) => JsonResponse(serde_json::json!({"status": "ok"})).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            JsonResponse(serde_json::json!({"error": format!("Memory store failed: {e}")})),
        )
            .into_response(),
    }
}

pub async fn handle_api_memory_delete<A: MemoryAuth, S, C, H>(
    State(state): State<AppState<S, C, H>>,
    headers: HeaderMap,
    Path(key): Path<String>,
) -> impl IntoResponse {
    if let Err(e) = A::require_auth(&state, &headers) {
        return e.into_response();
    }

    match state.mem.forget(&key).await {
        Ok(deleted) => {
            JsonResponse(serde_json::json!({"status": "ok", "deleted": deleted})).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            JsonResponse(serde_json::json!({"error": format!("Memory forget failed: {e}")})),
        )
            .into_response(),
    }
}

#[cfg(test)]
#[path = "memory_tests.rs"]
mod memory_tests;

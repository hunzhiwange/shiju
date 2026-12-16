use model_types as llm;
use serde_json::Value;

pub use crate::processor_clock::now_ms;

pub fn tool_calls_to_assistant_message(
    tool_calls: &[llm::ToolCall],
    reasoning_content: &str,
) -> Value {
    let calls = tool_calls
        .iter()
        .map(|c| {
            let mut call = serde_json::json!({
                "id": c.id,
                "type": "function",
                "function": { "name": c.name, "arguments": c.arguments }
            });
            if let Some(namespace) = &c.namespace {
                call["namespace"] = serde_json::json!(namespace);
            }
            call
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "role": "assistant",
        "tool_calls": calls,
        "reasoning_content": reasoning_content
    })
}

pub fn tool_result_to_message(tool_call_id: &str, content: &str) -> Value {
    serde_json::json!({ "role": "tool", "tool_call_id": tool_call_id, "content": content })
}

pub fn assistant_message_with_reasoning(content: &str, reasoning_content: &str) -> Value {
    serde_json::json!({
        "role": "assistant",
        "content": content,
        "reasoning_content": reasoning_content
    })
}

#[cfg(test)]
#[path = "message_format_tests.rs"]
mod message_format_tests;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn retrieve_knowledge(
    store: &agent_knowledge::store::SqliteKnowledgeStore,
    ids: &[String],
    query: &str,
    budget: u64,
) -> Option<
    Result<
        (Value, Vec<vw_api_chat::chat::KnowledgeSourceDto>),
        vw_api_chat::chat::KnowledgeRetrievalStatus,
    >,
> {
    let query = knowledge_question(query);
    if ids.is_empty() || query.is_empty() {
        return None;
    }
    let request = vw_api_knowledge::KnowledgeRetrieveRequest {
        query,
        dataset_ids: ids.to_vec(),
        top_k: 5,
        score_threshold: None,
        metadata_filter: None,
        include_context: false,
    };
    Some(match agent_knowledge::chat::retrieve(store, request).await {
        Ok(result) => crate::context_injection::knowledge_reference(result.chunks, budget),
        Err(_) => Err(vw_api_chat::chat::KnowledgeRetrievalStatus::Failed),
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn knowledge_question(query: &str) -> String {
    let text = query.split("<session_control_selection>").next().unwrap_or_default();
    let text = text.split("[Resource: ").next().unwrap_or_default();
    agent_multimodal::parse_image_markers(text).0
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn prefetch_knowledge(
    config: &agent_config::runtime_schema::Config,
    tenant: vw_api_transport::TenantScope,
    ids: &[String],
    question: &str,
    budget: u64,
    assistant: &str,
    cancel: &tokio_util::sync::CancellationToken,
) -> Option<(Option<Value>, crate::processor_events::StreamEvent)> {
    use crate::processor_events::StreamEvent;
    use vw_api_chat::chat::{
        KnowledgeRetrievalEvent, KnowledgeRetrievalStatus, KnowledgeSourcesEvent,
    };
    let result = tokio::select! {
        biased;
        _ = cancel.cancelled() => return None,
        outcome = async {
            let store = agent_knowledge::runtime_store::knowledge_store_from_config(
                config.clone(), &agent_paths::paths().home, tenant,
            );
            match store {
                Ok(store) => retrieve_knowledge(&store, ids, question, budget).await,
                Err(_) => Some(Err(KnowledgeRetrievalStatus::Failed)),
            }
        } => outcome?,
    };
    let message_id = assistant.into();
    Some(match result {
        Ok((message, sources)) => (
            Some(message),
            StreamEvent::KnowledgeSources(KnowledgeSourcesEvent { message_id, sources }),
        ),
        Err(status) => {
            (None, StreamEvent::KnowledgeRetrieval(KnowledgeRetrievalEvent { message_id, status }))
        }
    })
}

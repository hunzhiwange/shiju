use crate::processor_events::StreamEvent;
use vw_api_chat::chat::{
    KnowledgeRetrievalEvent, KnowledgeRetrievalStatus, KnowledgeSourceDto, KnowledgeSourcesEvent,
};

use model_types as llm;
use serde_json::Value;

pub use crate::processor_clock::now_ms;

pub(crate) fn tool_step_assistant_message(
    ordinary_calls: &[llm::ToolCall],
    text: &str,
    reasoning_content: &str,
) -> Option<Value> {
    // Native search calls are recorded separately after the visible progress message.
    let mut message = if ordinary_calls.is_empty() {
        if text.trim().is_empty() {
            return None;
        }
        serde_json::json!({ "role": "assistant" })
    } else {
        tool_calls_to_assistant_message(ordinary_calls, reasoning_content)
    };
    if !text.trim().is_empty() {
        message["content"] = Value::String(text.to_owned());
    }
    Some(message)
}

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

/// Owned by one runner invocation. Only opaque handles enter checkpoints and raw history.
#[derive(Default)]
pub struct KnowledgeTurn {
    sources: Vec<KnowledgeSourceDto>,
    pending: std::collections::HashMap<String, Result<Value, KnowledgeRetrievalStatus>>,
    published: usize,
    reported: std::collections::HashSet<String>,
}

impl KnowledgeTurn {
    pub fn stage(
        &mut self,
        name: &str,
        success: bool,
        output: &str,
        selected: &[String],
    ) -> String {
        use KnowledgeRetrievalStatus::{Failed, NoMatch};
        let parse = || {
            if !success {
                return Err(Failed);
            }
            let value: Value = serde_json::from_str(output).map_err(|_| Failed)?;
            let hits = match name {
                "knowledge_search" => value
                    .get("chunks")
                    .and_then(Value::as_array)
                    .ok_or(Failed)?
                    .as_slice(),
                "knowledge_read" if value.get("chunks").is_none() => {
                    std::slice::from_ref(&value)
                }
                _ => return Err(Failed),
            };
            if hits.is_empty() {
                return Err(NoMatch);
            }
            for hit in hits {
                if ["dataset_id", "document_id", "chunk_id", "content"]
                    .iter()
                    .any(|key| hit[*key].as_str().is_none_or(|s| s.trim().is_empty()))
                    || !selected.iter().any(|id| hit["dataset_id"] == id.as_str())
                {
                    return Err(Failed);
                }
            }
            Ok(value)
        };
        let token = format!("Temporary knowledge result {}", uuid::Uuid::new_v4());
        self.pending.insert(token.clone(), parse());
        token
    }

    pub(crate) fn has_results(&self) -> bool {
        !self.pending.is_empty() || self.published < self.sources.len()
    }

    pub fn project(
        &mut self,
        assistant: &str,
        messages: &mut [Value],
        mut budget: u64,
        emit: &mut impl FnMut(StreamEvent) -> bool,
    ) -> bool {
        for message in messages {
            if message["role"] != "tool" {
                continue;
            }
            let Some(content) = message["content"].as_str() else { continue };
            // Batch results separate their children with blank lines. Never parse model text as a source.
            if !content.lines().any(|line| self.pending.contains_key(line)) {
                continue;
            }
            let mut lines = Vec::new();
            for line in content.split('\n') {
                let Some(entry) = self.pending.get(line) else {
                    lines.push(line.to_owned());
                    continue;
                };
                let before = self.sources.len();
                let rendered = entry.as_ref().map_err(Clone::clone).and_then(|value| {
                    let text = Self::numbered(&mut self.sources, value.clone());
                    let cost = crate::context_governance::context_usage_tokens(
                        &[Value::String(text.clone())],
                        &[],
                        &[],
                        None,
                    );
                    if cost > budget {
                        self.sources.truncate(before);
                        return Err(KnowledgeRetrievalStatus::Failed);
                    }
                    budget -= cost;
                    Ok(text)
                });
                match rendered {
                    Ok(text) => lines.push(text),
                    Err(status) => {
                        lines.push(
                            match status {
                                KnowledgeRetrievalStatus::NoMatch => {
                                    "No matching knowledge chunks."
                                }
                                KnowledgeRetrievalStatus::Failed => "Knowledge retrieval failed.",
                            }
                            .into(),
                        );
                        if self.reported.insert(line.to_owned())
                            && !emit(StreamEvent::KnowledgeRetrieval(KnowledgeRetrievalEvent {
                                message_id: assistant.into(),
                                status,
                            }))
                        {
                            return false;
                        }
                    }
                }
            }
            message["content"] = Value::String(lines.join("\n"));
        }
        if self.sources.len() == self.published {
            return true;
        }
        self.published = self.sources.len();
        emit(StreamEvent::KnowledgeSources(KnowledgeSourcesEvent {
            message_id: assistant.into(),
            sources: self.sources.clone(),
        }))
    }

    fn numbered(sources: &mut Vec<KnowledgeSourceDto>, mut value: Value) -> String {
        let hits = if value.get("chunks").is_some() {
            value["chunks"].as_array_mut().unwrap().as_mut_slice()
        } else {
            std::slice::from_mut(&mut value)
        };
        for hit in hits {
            let index = sources
                .iter()
                .position(|s| {
                    hit["dataset_id"] == s.dataset_id
                        && hit["document_id"] == s.document_id
                        && hit["chunk_id"] == s.chunk_id
                })
                .unwrap_or_else(|| {
                    let index = sources.len();
                    sources.push(KnowledgeSourceDto {
                        number: std::num::NonZeroU32::new(index as u32 + 1).unwrap(),
                        dataset_id: hit["dataset_id"].as_str().unwrap().into(),
                        document_id: hit["document_id"].as_str().unwrap().into(),
                        chunk_id: hit["chunk_id"].as_str().unwrap().into(),
                        title: hit["title"].as_str().unwrap_or_default().into(),
                        location: format!("offset {}", hit["offset"].as_u64().unwrap_or_default()),
                    });
                    index
                });
            hit["number"] = serde_json::json!(sources[index].number);
        }
        value.to_string().replace('<', "\\u003c").replace('>', "\\u003e")
    }
}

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

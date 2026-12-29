use agent_multimodal::context::ImageTurnContext;
use crate::session_memory::{Message, Role, Session};
use crate::context_injection;
use session_instructions::Resolved;
use serde_json::Value;

pub const INTERNAL_INPUT_SOURCE_OPTION: &str = "_vw_input_source";
const INTERNAL_MESSAGE_SOURCE_FIELD: &str = "_vw_source";

#[derive(Debug, Clone, PartialEq)]
pub struct AssembledProtocolMessages {
    pub messages: Vec<Value>,
    pub message_sources: Vec<Value>,
}

impl std::ops::Deref for AssembledProtocolMessages {
    type Target = [Value];

    fn deref(&self) -> &Self::Target {
        &self.messages
    }
}

pub fn context_message_source(form: &str, entries: &[String]) -> Value {
    serde_json::json!({
        "kind": "context",
        "form": form,
        "entries": entries,
    })
}

pub fn sourced_protocol_message(mut message: Value, source: Value) -> Value {
    if let Some(object) = message.as_object_mut() {
        object.insert(INTERNAL_MESSAGE_SOURCE_FIELD.to_string(), source);
    }
    message
}

pub fn annotate_current_user_source(messages: &mut [Value], source: Value) {
    let Some(message) = messages
        .iter_mut()
        .rfind(|message| message.get("role").and_then(Value::as_str) == Some("user"))
    else {
        return;
    };
    if let Some(object) = message.as_object_mut() {
        object.insert(INTERNAL_MESSAGE_SOURCE_FIELD.to_string(), source);
    }
}

pub fn input_source_from_options(options: &Value) -> Option<Value> {
    options.get(INTERNAL_INPUT_SOURCE_OPTION).filter(|source| source.is_object()).cloned()
}

fn split_message_sources(mut messages: Vec<Value>) -> AssembledProtocolMessages {
    let message_sources = messages
        .iter_mut()
        .map(|message| {
            let Some(object) = message.as_object_mut() else { return Value::Null };
            object.remove("source");
            object.remove(INTERNAL_MESSAGE_SOURCE_FIELD).unwrap_or(Value::Null)
        })
        .collect();
    AssembledProtocolMessages { messages, message_sources }
}

pub fn session_message_to_llm_message(message: &Message) -> Option<serde_json::Value> {
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(message.role, Role::Tool)
        && serde_json::from_str::<crate::native_history::NativeHistoryItem>(
            &message.content,
        )
        .is_ok()
    {
        return Some(serde_json::json!({ "role": "native", "content": message.content }));
    }
    match message.role {
        Role::User => Some(serde_json::json!({ "role": "user", "content": message.content })),
        Role::Assistant => {
            Some(serde_json::json!({ "role": "assistant", "content": message.content }))
        }
        Role::System => Some(serde_json::json!({ "role": "system", "content": message.content })),
        Role::Developer => {
            Some(serde_json::json!({ "role": "developer", "content": message.content }))
        }
        Role::Tool => Some(serde_json::json!({ "role": "assistant", "content": message.content })),
    }
}

pub fn extend_llm_messages_from_session_range(
    llm_messages: &mut Vec<serde_json::Value>,
    session: &Session,
    start_index: usize,
) {
    llm_messages
        .extend(session.messages.iter().skip(start_index).flat_map(session_message_to_llm_messages))
}

pub fn session_messages_to_llm_messages(session: &Session) -> Vec<serde_json::Value> {
    session.messages.iter().flat_map(session_message_to_llm_messages).collect()
}

// A shell card can contain the entire process result twice, as text and as render metadata.
fn shell_card_without_duplicate_metadata(line: &str) -> Option<String> {
    let mut card = serde_json::from_str::<Value>(line).ok()?;
    let fields = card.as_object_mut()?;
    let metadata = fields.get("metadata")?;
    if !metadata["process_id"].is_string()
        || !fields.get("status")?.is_string()
        || !fields.get("input")?.is_string()
    {
        return None;
    }
    let result = serde_json::from_str::<Value>(fields.get("output")?.as_str()?).ok()?;
    if &result != metadata {
        return None;
    }
    fields.remove("metadata");
    Some(card.to_string())
}

pub(crate) fn deduplicate_shell_history(history: &mut [Value]) {
    for message in history {
        if message["role"] != "assistant" || message.get("tool_calls").is_some() {
            continue;
        }
        let Some(content) = message["content"].as_str() else { continue };
        if !content.contains("tool bash") {
            continue;
        }
        let mut projected = String::new();
        let mut shell_card = false;
        for (index, line) in content.split('\n').enumerate() {
            if index > 0 {
                projected.push('\n');
            }
            if shell_card && let Some(compact) = shell_card_without_duplicate_metadata(line) {
                projected.push_str(&compact);
            } else {
                projected.push_str(line);
            }
            shell_card = matches!(line, "tool bash" | "tool bash_wait" | "tool bash_cancel");
        }
        message["content"] = Value::String(projected);
    }
}

pub fn assemble_session_protocol_messages(
    history: &[Value],
    instructions: &[Resolved],
    invoked_skill_messages: &[Value],
    skill_listing: Option<Value>,
) -> Vec<Value> {
    assemble_session_protocol_messages_with_sources(
        history,
        instructions,
        invoked_skill_messages,
        skill_listing,
    )
    .messages
}

pub fn assemble_session_protocol_messages_with_sources(
    history: &[Value],
    instructions: &[Resolved],
    invoked_skill_messages: &[Value],
    skill_listing: Option<Value>,
) -> AssembledProtocolMessages {
    let injection = context_injection::assemble_agents_context(instructions, history);
    let instruction_entries =
        instructions.iter().map(|instruction| instruction.filepath.clone()).collect::<Vec<_>>();
    let instruction_source = context_message_source("instructions", &instruction_entries);
    let agents_messages = injection
        .transient_messages
        .iter()
        .map(|message| {
            sourced_protocol_message(
                serde_json::json!({
                    "role": message.role.as_str(),
                    "content": message.content,
                }),
                instruction_source.clone(),
            )
        })
        .collect::<Vec<_>>();
    let mut protocol_messages = invoked_skill_messages.to_vec();
    if let Some(skill_listing) = skill_listing {
        protocol_messages.push(skill_listing);
    }
    protocol_messages.extend(agents_messages);

    let insertion_index = injection
        .history
        .iter()
        .rposition(|message| message.get("role").and_then(Value::as_str) == Some("user"))
        .unwrap_or(0);
    let mut messages = Vec::with_capacity(injection.history.len() + protocol_messages.len());
    messages.extend(injection.history[..insertion_index].iter().cloned());
    messages.extend(protocol_messages);
    messages.extend(injection.history[insertion_index..].iter().cloned());
    split_message_sources(messages)
}

pub fn apply_image_turn_context(
    llm_messages: &mut [serde_json::Value],
    context: &ImageTurnContext,
) {
    context.rewrite_json_messages(llm_messages);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn native_protocol_message(
    item: crate::native_history::NativeHistoryItem,
) -> Value {
    serde_json::json!({"role":"native", "content":serde_json::to_string(&item)
        .expect("typed native history must serialize")})
}

pub fn session_message_to_llm_messages(message: &Message) -> Vec<Value> {
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(message.role, Role::Tool | Role::Assistant) {
        let mut projected = Vec::new();
        let mut consumed = 0;
        for (start, marker) in message.content.match_indices("tool tool_search\n") {
            if start < consumed || (start > 0 && !message.content[..start].ends_with('\n')) {
                continue;
            }
            let mut stream =
                serde_json::Deserializer::from_str(&message.content[start + marker.len()..])
                    .into_iter::<Value>();
            let Some(Ok(payload)) = stream.next() else { continue };
            let Some(items) = payload.get("_vw_native_history").and_then(Value::as_array) else {
                continue;
            };
            let text = &message.content[consumed..start];
            if !text.trim().is_empty() {
                projected.extend(session_message_to_llm_message(&Message {
                    role: message.role,
                    content: text.to_owned(),
                }));
            }
            projected.extend(
                items
                    .iter()
                    .map(|item| serde_json::json!({"role":"native", "content":item.to_string()})),
            );
            consumed = start + marker.len() + stream.byte_offset();
        }
        if consumed > 0 {
            let text = &message.content[consumed..];
            if !text.trim().is_empty() {
                projected.extend(session_message_to_llm_message(&Message {
                    role: message.role,
                    content: text.to_owned(),
                }));
            }
            return projected;
        }
    }
    session_message_to_llm_message(message).into_iter().collect()
}

#[cfg(test)]
#[path = "llm_messages_tests.rs"]
mod llm_messages_tests;

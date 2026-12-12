#[cfg(not(target_arch = "wasm32"))]
use aisdk::core::ToolCallInfo as AiToolCallInfo;
#[cfg(not(target_arch = "wasm32"))]
use aisdk::core::ToolResultInfo as AiToolResultInfo;
#[cfg(not(target_arch = "wasm32"))]
use serde_json::{Map, Value};
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;

#[cfg(not(target_arch = "wasm32"))]
use agent_multimodal as multimodal;
#[cfg(not(target_arch = "wasm32"))]
use model_types as provider;
#[cfg(not(target_arch = "wasm32"))]
use crate::Error;
#[cfg(not(target_arch = "wasm32"))]
use session_ui_types as models;

#[cfg(not(target_arch = "wasm32"))]
pub fn normalize_strict_object_required(schema: &mut Value) {
    let Some(obj) = schema.as_object_mut() else { return };

    let is_object = obj.get("type").and_then(Value::as_str) == Some("object")
        || obj.get("properties").and_then(Value::as_object).is_some();

    if is_object {
        obj.insert("additionalProperties".to_string(), Value::Bool(false));
    }

    if let Some(props_obj) = obj.get("properties").and_then(Value::as_object) {
        let mut required: Vec<String> = props_obj.keys().cloned().collect();
        required.sort();
        obj.insert(
            "required".to_string(),
            Value::Array(required.into_iter().map(Value::String).collect()),
        );
    }

    if let Some(props) = obj.get_mut("properties").and_then(Value::as_object_mut) {
        for (_, v) in props.iter_mut() {
            normalize_strict_object_required(v);
        }
    }

    if let Some(v) = obj.get_mut("items") {
        normalize_strict_object_required(v);
    }
    for key in ["anyOf", "allOf", "oneOf"] {
        if let Some(arr) = obj.get_mut(key).and_then(Value::as_array_mut) {
            for item in arr.iter_mut() {
                normalize_strict_object_required(item);
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn assistant_text_with_reasoning(obj: &Map<String, Value>) -> String {
    let text = openai_message_content_to_text(obj.get("content"));
    let reasoning =
        obj.get("reasoning_content").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    match (text.trim().is_empty(), reasoning.is_empty()) {
        (true, true) => String::new(),
        (false, true) => text,
        (true, false) => format!("[reasoning]\n{}", reasoning),
        (false, false) => format!("{}\n\n[reasoning]\n{}", text, reasoning),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn openai_message_content_to_text(content: Option<&Value>) -> String {
    let Some(content) = content else { return String::new() };
    if let Some(s) = content.as_str() {
        return s.to_string();
    }
    let Some(arr) = content.as_array() else { return String::new() };
    let mut out = String::new();
    for part in arr {
        let Some(ty) = part.get("type").and_then(Value::as_str) else { continue };
        if ty != "text" {
            continue;
        }
        if let Some(t) = part.get("text").and_then(Value::as_str) {
            out.push_str(t);
        }
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
fn image_url_from_content_part(part: &Value) -> Option<String> {
    let image_url = part.get("image_url")?;
    if let Some(url) = image_url.as_str() {
        let url = url.trim();
        return (!url.is_empty()).then(|| url.to_string());
    }
    let url = image_url.get("url").and_then(Value::as_str)?.trim();
    (!url.is_empty()).then(|| url.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn openai_user_content_to_aisdk_message(
    content: Option<&Value>,
) -> Option<aisdk::core::UserMessage> {
    let content = content?;

    if let Some(text) = content.as_str() {
        let (cleaned, refs) = multimodal::parse_image_markers(text);
        if refs.is_empty() {
            let trimmed = text.trim();
            return (!trimmed.is_empty()).then(|| aisdk::core::UserMessage::new(text.to_string()));
        }

        let mut parts = Vec::with_capacity(refs.len() + usize::from(!cleaned.is_empty()));
        if !cleaned.is_empty() {
            parts.push(aisdk::core::UserContentPart::Text(cleaned));
        }
        for image_ref in refs {
            parts.push(aisdk::core::UserContentPart::Image(aisdk::core::UserImage::new(image_ref)));
        }
        return (!parts.is_empty()).then(|| aisdk::core::UserMessage::from_parts(parts));
    }

    let arr = content.as_array()?;
    let mut parts = Vec::new();
    for part in arr {
        let Some(ty) = part.get("type").and_then(Value::as_str) else {
            continue;
        };
        match ty {
            "text" => {
                if let Some(text) = part.get("text").and_then(Value::as_str)
                    && !text.is_empty() {
                        parts.push(aisdk::core::UserContentPart::Text(text.to_string()));
                    }
            }
            "image_url" | "image" => {
                if let Some(url) = image_url_from_content_part(part) {
                    parts.push(aisdk::core::UserContentPart::Image(aisdk::core::UserImage::new(
                        url,
                    )));
                } else if let Some(url) = part.get("url").and_then(Value::as_str) {
                    let url = url.trim();
                    if !url.is_empty() {
                        parts.push(aisdk::core::UserContentPart::Image(
                            aisdk::core::UserImage::new(url.to_string()),
                        ));
                    }
                }
            }
            _ => {}
        }
    }

    (!parts.is_empty()).then(|| aisdk::core::UserMessage::from_parts(parts))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn openai_messages_to_aisdk_messages(
    messages: &Value,
    model: &provider::Model,
) -> Result<Vec<aisdk::core::Message>, Error> {
    let Some(arr) = messages.as_array() else {
        return Ok(Vec::new());
    };
    let normalized = super::native_history::normalize_history(arr).map_err(|error| {
        Error::Api(message_types::AssistantError::Unknown {
            message: format!("invalid native history: {error}"),
        })
    })?;
    let arr = &normalized;
    let mut out: Vec<aisdk::core::Message> = Vec::with_capacity(arr.len());
    let mut tool_name_by_id: HashMap<String, String> = HashMap::new();
    let is_deepseek_reasoner = model.api.id.contains("deepseek-reasoner")
        || model.provider_id.to_ascii_lowercase().contains("deepseek");
    let uses_anthropic_instructions = model.api.adapter.trim() == "anthropic"
        || model.api.url.trim().trim_end_matches('/').ends_with("/messages");
    let url = reqwest::Url::parse(model.api.url.trim()).ok();
    let responses = model.api.adapter.trim() == "openai-responses"
        || url.as_ref().is_some_and(|url| url.path().trim_end_matches('/').ends_with("/responses"));
    let preserves_developer = responses || url.as_ref().and_then(reqwest::Url::host_str) == Some("api.openai.com");

    let tool_result_message = |obj: &Map<String, Value>, tool_names: &HashMap<String, String>| {
        let id = obj.get("tool_call_id").and_then(Value::as_str).unwrap_or_default();
        let content = openai_message_content_to_text(obj.get("content"));
        let mut tool_result =
            AiToolResultInfo::new(tool_names.get(id).cloned().unwrap_or_default());
        tool_result.id(id.to_string());
        let output =
            serde_json::from_str::<Value>(&content).unwrap_or_else(|_| Value::String(content));
        tool_result.output(output);
        aisdk::core::Message::Tool(tool_result)
    };

    let mut message_index = 0usize;
    while message_index < arr.len() {
        let msg = &arr[message_index];
        let Some(obj) = msg.as_object() else {
            message_index += 1;
            continue;
        };
        let role = obj.get("role").and_then(Value::as_str).unwrap_or_default();

        if role == "native" {
            let item: super::native_history::NativeHistoryItem = serde_json::from_str(
                obj.get("content").and_then(Value::as_str).unwrap_or_default(),
            )
            .map_err(|error| {
                Error::Api(message_types::AssistantError::Unknown {
                    message: format!("invalid native history item: {error}"),
                })
            })?;
            out.push(item.into_message());
            message_index += 1;
            continue;
        }

        if role == "assistant" && !is_deepseek_reasoner {
            let text = openai_message_content_to_text(obj.get("content"));
            if !text.trim().is_empty() {
                out.push(aisdk::core::Message::Assistant(text.into()));
            }

            let mut tool_calls: Vec<(String, aisdk::core::Message)> = Vec::new();
            if let Some(source_tool_calls) = obj.get("tool_calls").and_then(Value::as_array) {
                for tc in source_tool_calls {
                    let Some(fn_obj) = tc.get("function").and_then(Value::as_object) else {
                        continue;
                    };
                    let id = tc.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
                    let name =
                        fn_obj.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
                    if id.trim().is_empty() || name.trim().is_empty() {
                        continue;
                    }
                    let args_str = fn_obj
                        .get("arguments")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    tool_name_by_id.insert(id.clone(), name.clone());
                    let mut tool_info = AiToolCallInfo::new(name);
                    tool_info.id(id.clone());
                    tool_info.tool.namespace =
                        tc.get("namespace").and_then(Value::as_str).map(str::to_owned);
                    let input = serde_json::from_str::<Value>(&args_str)
                        .unwrap_or_else(|_| Value::Object(Map::new()));
                    tool_info.input(input);
                    tool_calls.push((
                        id,
                        aisdk::core::Message::Assistant(aisdk::core::AssistantMessage {
                            content: aisdk::core::language_model::LanguageModelResponseContentType::ToolCall(
                                tool_info,
                            ),
                            usage: None,
                        }),
                    ));
                }
            }

            if responses {
                out.extend(tool_calls.into_iter().map(|(_, call)| call));
                message_index += 1;
                continue;
            }

            if !tool_calls.is_empty() {
                let mut tool_result_end = message_index + 1;
                while tool_result_end < arr.len()
                    && arr[tool_result_end].get("role").and_then(Value::as_str) == Some("tool")
                {
                    tool_result_end += 1;
                }
                let tool_results = &arr[message_index + 1..tool_result_end];
                let mut consumed_results = vec![false; tool_results.len()];

                for (tool_call_id, tool_call) in tool_calls {
                    out.push(tool_call);
                    if let Some((result_index, result_obj)) =
                        tool_results.iter().enumerate().find_map(|(index, result)| {
                            if consumed_results[index] {
                                return None;
                            }
                            let result_obj = result.as_object()?;
                            (result_obj.get("tool_call_id").and_then(Value::as_str)
                                == Some(tool_call_id.as_str()))
                            .then_some((index, result_obj))
                        })
                    {
                        consumed_results[result_index] = true;
                        out.push(tool_result_message(result_obj, &tool_name_by_id));
                    }
                }

                for (result_index, result) in tool_results.iter().enumerate() {
                    if !consumed_results[result_index]
                        && let Some(result_obj) = result.as_object() {
                            out.push(tool_result_message(result_obj, &tool_name_by_id));
                        }
                }

                message_index = tool_result_end;
                continue;
            }

            message_index += 1;
            continue;
        }

        match role {
            "system" | "developer" if uses_anthropic_instructions || !preserves_developer => {
                let text = openai_message_content_to_text(obj.get("content"));
                if !text.trim().is_empty() {
                    if let Some(aisdk::core::Message::System(system)) = out
                        .iter_mut()
                        .find(|message| matches!(message, aisdk::core::Message::System(_)))
                    {
                        system.content.push_str("\n\n");
                        system.content.push_str(&text);
                    } else {
                        out.push(aisdk::core::Message::System(text.into()));
                    }
                }
            }
            "system" => {
                let text = openai_message_content_to_text(obj.get("content"));
                if !text.trim().is_empty() {
                    out.push(aisdk::core::Message::System(text.into()));
                }
            }
            "user" => {
                if let Some(user) = openai_user_content_to_aisdk_message(obj.get("content")) {
                    out.push(aisdk::core::Message::User(user));
                }
            }
            "assistant" => {
                let text = assistant_text_with_reasoning(obj);
                if !text.trim().is_empty() {
                    out.push(aisdk::core::Message::Assistant(text.into()));
                }
            }
            "tool" => {
                let id = obj.get("tool_call_id").and_then(Value::as_str).unwrap_or_default();
                let content = openai_message_content_to_text(obj.get("content"));
                if is_deepseek_reasoner {
                    let text = if id.trim().is_empty() {
                        format!("[tool_result]\n{}", content)
                    } else {
                        format!("[tool_result:{}]\n{}", id, content)
                    };
                    out.push(aisdk::core::Message::User(text.into()));
                    message_index += 1;
                    continue;
                }
                out.push(tool_result_message(obj, &tool_name_by_id));
            }
            "developer" => {
                let text = openai_message_content_to_text(obj.get("content"));
                if !text.trim().is_empty() {
                    out.push(aisdk::core::Message::Developer(text));
                }
            }
            _ => {}
        }

        message_index += 1;
    }

    Ok(out)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn stop_sequences_from_value(v: &Value) -> Option<Vec<String>> {
    match v {
        Value::String(s) => {
            let s = s.trim();
            if s.is_empty() { None } else { Some(vec![s.to_string()]) }
        }
        Value::Array(arr) => {
            let out = arr
                .iter()
                .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>();
            if out.is_empty() { None } else { Some(out) }
        }
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn token_usage_from_openai_usage(v: &Value) -> models::TokenUsage {
    models::TokenUsage {
        input_tokens: v
            .get("prompt_tokens")
            .or_else(|| v.get("input_tokens"))
            .and_then(Value::as_i64)
            .unwrap_or_default(),
        output_tokens: v
            .get("completion_tokens")
            .or_else(|| v.get("output_tokens"))
            .and_then(Value::as_i64)
            .unwrap_or_default(),
        cached_tokens: v
            .pointer("/prompt_tokens_details/cached_tokens")
            .or_else(|| v.pointer("/input_tokens_details/cached_tokens"))
            .and_then(Value::as_i64)
            .unwrap_or_default(),
        reasoning_tokens: v
            .pointer("/completion_tokens_details/reasoning_tokens")
            .or_else(|| v.get("reasoning_tokens"))
            .and_then(Value::as_i64)
            .unwrap_or_default(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn token_usage_from_aisdk_usage(
    u: &aisdk::core::language_model::Usage,
) -> models::TokenUsage {
    models::TokenUsage {
        input_tokens: u.input_tokens.unwrap_or(0) as i64,
        output_tokens: u.output_tokens.unwrap_or(0) as i64,
        cached_tokens: u.cached_tokens.unwrap_or(0) as i64,
        reasoning_tokens: u.reasoning_tokens.unwrap_or(0) as i64,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn take_next_sse_event(buffer: &mut String) -> Option<String> {
    if let Some(pos) = buffer.find("\r\n\r\n") {
        let frame = buffer[..pos].to_string();
        buffer.drain(..pos + 4);
        return Some(frame);
    }
    if let Some(pos) = buffer.find("\n\n") {
        let frame = buffer[..pos].to_string();
        buffer.drain(..pos + 2);
        return Some(frame);
    }
    None
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub struct StreamingToolCallState {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

#[cfg(not(target_arch = "wasm32"))]
pub fn merge_tool_call_delta(
    states: &mut Vec<StreamingToolCallState>,
    idx: usize,
    call: &Value,
    fallback_idx: usize,
) {
    if states.len() <= idx {
        states.resize_with(idx + 1, StreamingToolCallState::default);
    }
    let state = &mut states[idx];
    if let Some(id) = call.get("id").and_then(Value::as_str)
        && !id.trim().is_empty()
    {
        state.id = id.to_string();
    }
    if let Some(function) = call.get("function").and_then(Value::as_object) {
        if let Some(name) = function.get("name").and_then(Value::as_str)
            && !name.trim().is_empty()
        {
            state.name = name.to_string();
        }
        if let Some(args) = function.get("arguments").and_then(Value::as_str)
            && !args.is_empty()
        {
            state.arguments.push_str(args);
        }
    }
    if state.id.trim().is_empty() {
        state.id = format!("call_{}", fallback_idx + 1);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn should_abort(rx: Option<&tokio::sync::watch::Receiver<bool>>) -> bool {
    rx.is_some_and(|r| *r.borrow())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "util_tests.rs"]
mod util_tests;

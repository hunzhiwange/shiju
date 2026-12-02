//! Resident Messages request projection; session relay validation stays unchanged.
use axum::http::StatusCode;
use model_protocols::ModelProtocol;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const BAD: StatusCode = StatusCode::BAD_REQUEST;
const UNSUPPORTED: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;

enum AssistantPart {
    Text(String),
    Reasoning(Value),
    ToolCall,
}

pub fn to_responses(body: &Value) -> Result<Value, StatusCode> {
    let mut normalized = body.clone();
    let messages = normalized.get_mut("messages").and_then(Value::as_array_mut).ok_or(BAD)?;
    let mut layouts = BTreeMap::new();
    for message in messages.iter_mut().filter(|message| message["role"] == "assistant") {
        let Some(blocks) = message["content"].as_array() else { continue };
        if !blocks.iter().any(|block| {
            matches!(block["type"].as_str(), Some("tool_use" | "thinking" | "redacted_thinking"))
        }) {
            continue;
        }

        // Chat expects one assistant message per tool round. Keep its calls together
        // for history validation, and use a request-local marker to restore block order.
        let marker = uuid::Uuid::new_v4().simple().to_string();
        let mut content = vec![json!({"type":"text","text":format!("{marker}\n")})];
        let mut layout = Vec::new();
        let mut calls = Vec::new();
        for block in blocks {
            match block["type"].as_str() {
                Some("thinking" | "redacted_thinking") => {
                    layout.push(AssistantPart::Reasoning(replay_reasoning(block)?));
                }
                Some("tool_use") => {
                    calls.push(block.clone());
                    layout.push(AssistantPart::ToolCall);
                }
                Some("text") => {
                    content.push(block.clone());
                    let text = block["text"].as_str().ok_or(BAD)?;
                    if !text.is_empty() {
                        match layout.last_mut() {
                            Some(AssistantPart::Text(previous)) => previous.push_str(text),
                            _ => layout.push(AssistantPart::Text(text.into())),
                        }
                    }
                }
                _ => return Err(UNSUPPORTED),
            }
        }
        content.extend(calls);
        message["content"] = content.into();
        layouts.insert(marker, layout);
    }

    let mut output = convert(&normalized)?;
    if layouts.is_empty() {
        return Ok(output);
    }
    let mut input = std::mem::take(output["input"].as_array_mut().ok_or(BAD)?).into_iter();
    let mut restored = Vec::new();
    while let Some(item) = input.next() {
        let layout = if item["role"] == "assistant" {
            item["content"]
                .as_str()
                .or_else(|| item["content"][0]["text"].as_str())
                .and_then(|text| text.split_once('\n'))
                .and_then(|(marker, _)| layouts.remove(marker))
        } else {
            None
        };
        let Some(layout) = layout else {
            restored.push(item);
            continue;
        };
        for part in layout {
            restored.push(match part {
                AssistantPart::Text(text) => json!({
                    "type":"message","role":"assistant","content":text
                }),
                AssistantPart::Reasoning(item) => item,
                AssistantPart::ToolCall => {
                    input.next().filter(|call| call["type"] == "function_call").ok_or(BAD)?
                }
            });
        }
    }
    if !layouts.is_empty() {
        return Err(BAD);
    }
    output["input"] = restored.into();
    Ok(output)
}

fn replay_reasoning(block: &Value) -> Result<Value, StatusCode> {
    if block["type"] == "thinking" {
        super::messages::object_keys(block, &["type", "thinking", "signature"])?;
        if !block["thinking"].is_string() {
            return Err(BAD);
        }
    } else {
        super::messages::object_keys(block, &["type", "data"])?;
    }
    super::reasoning_bridge::openai_reasoning_item_from_anthropic_block(block)
        .filter(|item| {
            item["encrypted_content"].as_str().is_some_and(|content| !content.is_empty())
        })
        .ok_or(UNSUPPORTED)
}

fn convert(body: &Value) -> Result<Value, StatusCode> {
    let (normalized, hosted, search) = super::hosted_search::request(body)?;
    let mut chat = super::messages_chat_request::to_chat(&normalized)?;
    // Active Claude thinking and context editing have no equivalent here. The
    // target transport still has to check whether the selected model accepts
    // explicit disabling and the supplied sampling controls.
    if normalized["thinking"]["type"] == "disabled" {
        chat["reasoning_effort"] = "none".into();
    }
    // Instructions are request-wide in Responses. Keep source annotation cleanup
    // in the existing Messages owner rather than maintaining a second parser.
    let messages = chat["messages"].as_array_mut().ok_or(StatusCode::BAD_REQUEST)?;
    let instructions = if messages.first().is_some_and(|message| message["role"] == "system") {
        Some(messages.remove(0)["content"].clone())
    } else {
        None
    };
    let mut output = super::tool_media::request(ModelProtocol::Responses, &chat)?;
    if let Some(instructions) = instructions {
        output["instructions"] = instructions;
    }
    if let Some(hosted) = hosted {
        // The text bridge omits tools when no function definitions remain.
        if output.get("tools").is_none() {
            output["tools"] = json!([]);
        }
        output["tools"].as_array_mut().ok_or(StatusCode::BAD_REQUEST)?.push(hosted);
        output["include"] = json!(["web_search_call.action.sources"]);
        if let Some(max) = search.max {
            output["max_tool_calls"] = max.into();
        }
        if body["tool_choice"]["type"] == "tool"
            && body["tool_choice"]["name"] == search.name.as_deref().unwrap_or("")
        {
            output["tool_choice"] = json!({"type":"web_search"});
        }
    }
    // Preserve the caller's bound; silently increasing a probe budget changes
    // request semantics. Provider-specific minimums belong to its contract.
    Ok(output)
}

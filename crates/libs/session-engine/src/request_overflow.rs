use serde_json::Value;
use message_types::AssistantError;

#[doc(hidden)]
pub fn llm_error_message(error: &str) -> String {
    serde_json::from_str::<Value>(error)
        .ok()
        .and_then(|value| value.get("message").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| error.to_string())
}

fn replay_is_unsafe(error: Option<&AssistantError>) -> bool {
    matches!(
        error,
        Some(AssistantError::APIError { metadata: Some(metadata), .. })
            if metadata.get("replay_safe").is_some_and(|value| value == "false")
    )
}

pub(crate) fn is_payload_too_large(raw: &str, parsed: Option<&AssistantError>) -> bool {
    let message = match parsed {
        Some(AssistantError::APIError { status_code: Some(status), .. }) => return *status == 413,
        Some(AssistantError::APIError { message, .. } | AssistantError::Unknown { message }) => {
            message.as_str()
        }
        None => raw,
        _ => return false,
    };
    message
        .strip_prefix("HTTP 413")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(':') || rest.starts_with(' '))
}

pub fn is_prompt_too_long_error(error: &str) -> bool {
    let parsed = serde_json::from_str::<AssistantError>(error).ok();
    !replay_is_unsafe(parsed.as_ref()) && has_prompt_overflow_message(error, parsed.as_ref())
}

fn has_prompt_overflow_message(error: &str, parsed: Option<&AssistantError>) -> bool {
    match parsed {
        Some(AssistantError::ContextOverflowError { .. }) => return true,
        Some(
            AssistantError::ProviderAuthError { .. }
            | AssistantError::APIError { status_code: Some(401 | 403), .. },
        ) => return false,
        _ => {}
    }
    let normalized = llm_error_message(error).to_ascii_lowercase();
    [
        "context length",
        "context window",
        "prompt too long",
        "too many tokens",
        "context overflow",
        "context_length_exceeded",
        "input too long",
        "input length exceeds",
    ]
    .iter()
    .any(|marker| normalized.contains(marker))
}

pub(crate) const CONTEXT_LIMIT_MESSAGE: &str =
    "上下文超出模型输入上限，请缩短输入、减少附件或新建会话";

pub(crate) fn overflow_message(error: &str, compacted: bool) -> &'static str {
    let parsed = serde_json::from_str::<AssistantError>(error).ok();
    if !is_payload_too_large(error, parsed.as_ref()) {
        CONTEXT_LIMIT_MESSAGE
    } else if compacted {
        "自动压缩后请求仍过大（HTTP 413），请减少附件或新建会话"
    } else {
        "模型请求过大（HTTP 413），请缩短输入或减少附件后重试"
    }
}

pub fn input_length_range_max(error: &str) -> Option<u64> {
    let normalized = llm_error_message(error).to_ascii_lowercase();
    let range = normalized.split_once("range of input length should be [")?.1.split_once(']')?.0;
    let (min, max) = range.split_once(',')?;
    let min = min.trim().parse::<u64>().ok()?;
    let max = max.trim().parse::<u64>().ok()?;
    (min == 1 && max > min).then_some(max)
}

pub fn is_request_too_long_error(error: &str, messages: &[Value]) -> bool {
    let parsed = serde_json::from_str::<AssistantError>(error).ok();
    if replay_is_unsafe(parsed.as_ref()) {
        return false;
    }
    if is_payload_too_large(error, parsed.as_ref())
        || has_prompt_overflow_message(error, parsed.as_ref())
    {
        return true;
    }
    let Some(max) = input_length_range_max(error) else { return false };
    fn text_bytes(value: &Value) -> u64 {
        match value {
            Value::String(text) => text.len() as u64,
            Value::Array(items) => {
                items.iter().fold(0_u64, |n, item| n.saturating_add(text_bytes(item)))
            }
            Value::Object(fields) => {
                fields.values().fold(0_u64, |n, item| n.saturating_add(text_bytes(item)))
            }
            _ => 0,
        }
    }
    if messages.iter().any(|item| {
        text_bytes(&item["content"]) == 0 && item["tool_calls"].as_array().is_none_or(Vec::is_empty)
    }) {
        return false;
    }
    messages.iter().fold(0_u64, |n, item| {
        n.saturating_add(text_bytes(&item["content"]))
            .saturating_add(text_bytes(&item["tool_calls"]))
    }) > max
}

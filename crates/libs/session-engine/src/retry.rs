use message_types as message;
use serde_json::Value;
#[cfg(test)]
use crate::retry_delay::{pow_u64, header_value_case_insensitive};
use std::time::Duration;

pub use crate::retry_delay::{
    RETRY_INITIAL_DELAY, RETRY_BACKOFF_FACTOR, RETRY_MAX_DELAY_NO_HEADERS, RETRY_MAX_DELAY, delay,
};

pub async fn sleep(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms.min(RETRY_MAX_DELAY))).await;
}

fn parse_json_message(message: &str) -> Option<Value> {
    let msg = message.trim();
    if msg.is_empty() {
        return None;
    }
    serde_json::from_str::<Value>(msg).ok()
}

fn json_get_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

pub fn retryable(error: &message::AssistantError) -> Option<String> {
    match error {
        message::AssistantError::ContextOverflowError { .. } => None,

        message::AssistantError::APIError { message, is_retryable, .. } => {
            if !*is_retryable {
                return None;
            }

            if message.contains("Overloaded") {
                return Some("Provider is overloaded".to_string());
            }

            Some(message.clone())
        }

        message::AssistantError::Unknown { message }
        | message::AssistantError::MessageAbortedError { message }
        | message::AssistantError::ProviderAuthError { message, .. } => {
            let json = parse_json_message(message)?;

            if !json.is_object() {
                return None;
            }

            let code = json_get_str(&json, "code").unwrap_or_default();

            if json_get_str(&json, "type") == Some("error")
                && json.get("error").and_then(|e| e.get("type")).and_then(Value::as_str)
                    == Some("too_many_requests")
            {
                return Some("Too Many Requests".to_string());
            }

            let code_lower = code.to_ascii_lowercase();
            if code_lower.contains("exhausted") || code_lower.contains("unavailable") {
                return Some("Provider is overloaded".to_string());
            }

            if json_get_str(&json, "type") == Some("error")
                && json
                    .get("error")
                    .and_then(|e| e.get("code"))
                    .and_then(Value::as_str)
                    .is_some_and(|c| c.contains("rate_limit"))
            {
                return Some("Rate Limited".to_string());
            }

            serde_json::to_string(&json).ok()
        }

        _ => None,
    }
}
#[cfg(test)]
#[path = "retry_tests.rs"]
mod retry_tests;

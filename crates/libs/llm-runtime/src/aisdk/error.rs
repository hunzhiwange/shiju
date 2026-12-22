#[cfg(not(target_arch = "wasm32"))]
use aisdk::Error as AiError;
#[cfg(not(target_arch = "wasm32"))]
use serde_json::Value;

#[cfg(not(target_arch = "wasm32"))]
pub fn aisdk_error_source_chain(e: &AiError) -> Option<String> {
    let mut parts = Vec::new();
    let mut current = std::error::Error::source(e);

    while let Some(source) = current {
        let text = source.to_string();
        if !text.trim().is_empty() {
            parts.push(text);
        }
        current = std::error::Error::source(source);
    }

    if parts.is_empty() { None } else { Some(parts.join(" | caused_by: ")) }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn is_retryable_transport_error(
    details: &str,
    raw_error: &str,
    source_chain: Option<&str>,
) -> bool {
    let mut text = format!("{details}\n{raw_error}");
    if let Some(chain) = source_chain {
        text.push('\n');
        text.push_str(chain);
    }
    let normalized = text.to_ascii_lowercase();
    normalized.contains("error decoding response body")
        || normalized.contains("eof while parsing a value")
        || normalized.contains("error sending request for url")
        || [
            "connection refused",
            "connection reset",
            "connection closed",
            "network is unreachable",
            "network unreachable",
            "dns error",
            "failed to lookup address",
            "timed out",
        ]
        .iter()
        .any(|marker| normalized.contains(marker))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn aisdk_assistant_error_log_fields(
    assistant_error: &message_types::AssistantError,
) -> serde_json::Map<String, Value> {
    let mut fields = serde_json::Map::new();

    match assistant_error {
        message_types::AssistantError::APIError {
            message,
            status_code,
            response_body,
            metadata,
            ..
        } => {
            fields.insert("error".to_string(), Value::String(message.clone()));
            if let Some(code) = status_code {
                fields.insert("statusCode".to_string(), Value::from(*code));
            }
            if let Some(body) = response_body.as_ref() {
                fields.insert("responseBody".to_string(), Value::String(body.clone()));
            }
            if let Some(metadata) = metadata.as_ref() {
                let meta_obj = metadata
                    .iter()
                    .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                    .collect::<serde_json::Map<String, Value>>();
                fields.insert("metadata".to_string(), Value::Object(meta_obj));
            }
        }
        other => {
            fields.insert(
                "error".to_string(),
                Value::String(serde_json::to_string(other).unwrap_or_else(|_| "?".to_string())),
            );
        }
    }

    fields
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn assistant_error_from_stream(
    provider_id: &str,
    error: AiError,
    via_session_relay: bool,
) -> message_types::AssistantError {
    let mut error = assistant_error_from_aisdk(provider_id, error);
    if via_session_relay
        && let message_types::AssistantError::APIError {
            status_code: Some(502), message, metadata: Some(metadata), ..
        } = &mut error
        && let Some(body) = message.strip_prefix("HTTP 502: ")
        && let Ok(body) = serde_json::from_str::<Value>(body)
        && body["error"]["code"].as_str()
            == Some(model_protocol::responses::UpstreamConnectionFailed::CODE)
    {
        metadata.insert("connection_failure".into(), "true".into());
    }
    error
}

#[cfg(not(target_arch = "wasm32"))]
pub fn assistant_error_from_aisdk(
    provider_id: &str,
    e: AiError,
) -> message_types::AssistantError {
    let raw_error = e.to_string();
    let source_chain = aisdk_error_source_chain(&e);

    match e {
        AiError::MissingField(field) => {
            message_types::AssistantError::ProviderAuthError {
                provider_id: provider_id.to_string(),
                message: field,
            }
        }
        AiError::ApiError { details, status_code } => {
            let retryable = match status_code {
                Some(status) => status.as_u16() == 429 || status.is_server_error(),
                None => is_retryable_transport_error(&details, &raw_error, source_chain.as_deref()),
            };
            let mut metadata = std::collections::HashMap::from([
                ("source".to_string(), "aisdk".to_string()),
                ("raw_error".to_string(), raw_error.clone()),
            ]);
            let connection_text =
                format!("{details} {raw_error} {}", source_chain.as_deref().unwrap_or_default())
                    .to_ascii_lowercase();
            let connection_failure = [
                "error sending request for url",
                "connection refused",
                "connection reset",
                "connection closed",
                "network is unreachable",
                "network unreachable",
                "dns error",
                "failed to lookup address",
                "timed out",
            ]
            .iter()
            .any(|marker| connection_text.contains(marker));
            if status_code.is_none() && retryable && connection_failure {
                metadata.insert("connection_failure".into(), "true".into());
            }
            if let Some(chain) = source_chain.as_ref() {
                metadata.insert("error_chain".to_string(), chain.clone());
            }

            message_types::AssistantError::APIError {
                message: details,
                status_code: status_code.map(|s| s.as_u16() as i64),
                is_retryable: retryable,
                response_headers: None,
                response_body: source_chain.or(Some(raw_error)),
                metadata: Some(Box::new(metadata)),
            }
        }
        other => message_types::AssistantError::Unknown {
            message: other.to_string(),
        },
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod error_tests;

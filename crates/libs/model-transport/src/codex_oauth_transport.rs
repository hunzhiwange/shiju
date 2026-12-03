//! Official Codex OAuth wire boundary. Account lifecycle stays with the auth owner.
use axum::http::StatusCode;
use model_protocol::responses::UpstreamBadRequest;
use serde_json::{Value, json};

/// Never send an official account token to a provider-configured third party.
pub fn validate_url(url: &reqwest::Url) -> Result<(), StatusCode> {
    if url.scheme() != "https"
        || url.host_str() != Some("chatgpt.com")
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !matches!(
            url.path(),
            "/backend-api/codex/responses" | "/backend-api/codex/responses/compact"
        )
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    Ok(())
}

/// The official Codex endpoint accepts zstd JSON for large image and tool-history requests.
#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn compressed_request(
    request: reqwest::RequestBuilder,
    body: &Value,
) -> Result<reqwest::RequestBuilder, StatusCode> {
    let json = serde_json::to_vec(body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let compressed = tokio::task::spawn_blocking(move || zstd::bulk::compress(&json, 1))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(request
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(reqwest::header::CONTENT_ENCODING, "zstd")
        .body(compressed))
}

/// Translate defaults emitted by the ordinary Responses SDK to the Codex wire format.
pub(super) fn prepare_sdk_input(body: &mut Value) {
    let Some(request) = body.as_object_mut() else { return };
    if let Some(items) = request.get_mut("input").and_then(Value::as_array_mut) {
        for item in items {
            if item["role"] == "system" {
                item["role"] = "developer".into();
            }
            if item["role"] == "developer"
                && let Some([part]) = item["content"].as_array().map(Vec::as_slice)
                && part["type"] == "input_text"
                && let Some(text) = part["text"].as_str()
            {
                item["content"] = text.to_owned().into();
            }
            if let Some(parts) = item.get_mut("content").and_then(Value::as_array_mut) {
                for part in parts {
                    if part["type"] == "input_image"
                        && part["image_url"].is_string()
                        && let Some(fields) = part.as_object_mut()
                        && fields.get("file_id").is_some_and(Value::is_null)
                    {
                        fields.remove("file_id");
                    }
                }
            }
        }
    }
    // The SDK always serializes its default plain-text format and null verbosity.
    if request.get("text") == Some(&json!({"format":{"type":"text"},"verbosity":null})) {
        request.remove("text");
    }
    if let Some(tools) = request.get_mut("tools").and_then(Value::as_array_mut) {
        for tool in tools {
            // Ordinary SDK functions can contain schemas outside the strict subset.
            if tool["type"] == "function" {
                tool["strict"] = false.into();
            }
        }
    }
}

/// Codex sometimes sends a free-form detail instead of a machine-readable code.
pub(super) fn rejection(payload: &Value) -> UpstreamBadRequest {
    let message = payload["detail"]
        .as_str()
        .or_else(|| payload["error"]["message"].as_str())
        .unwrap_or_default();
    if message.starts_with("Unsupported parameter:") {
        UpstreamBadRequest::UnsupportedParameter
    } else if message.starts_with("Invalid schema for function ") {
        UpstreamBadRequest::InvalidToolSchema
    } else if message.ends_with("model is not supported when using Codex with a ChatGPT account.") {
        UpstreamBadRequest::ModelNotFound
    } else {
        UpstreamBadRequest::CodexRequestRejected
    }
}

#[cfg(test)]
#[path = "codex_oauth_transport_tests.rs"]
mod tests;

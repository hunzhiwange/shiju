use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tracing::{debug, error, warn};
use {
    vw_api_transport::id::COMPANY_ID_HEADER,
    vw_api_transport::id::PLATFORM_ID_HEADER,
    vw_api_transport::id::USER_ID_HEADER,
};

use gateway_endpoint::GatewayEndpoint;

const SANITIZED_PAYLOAD_MAX_CHARS: usize = 512;
const SANITIZED_FIELD_MAX_CHARS: usize = 128;
const REDACTED_VALUE: &str = "[REDACTED]";

pub fn apply_request_context(
    builder: reqwest::RequestBuilder,
    endpoint: &GatewayEndpoint,
) -> reqwest::RequestBuilder {
    let builder = builder
        .header(PLATFORM_ID_HEADER, endpoint.tenant_scope().platform_id().as_ref())
        .header(COMPANY_ID_HEADER, endpoint.tenant_scope().company_id().as_ref())
        .header(USER_ID_HEADER, endpoint.user_id().as_ref());
    let Some(auth) = endpoint.auth.as_ref() else {
        return builder;
    };

    if let Some(skey) = auth.skey.as_deref().filter(|value| !value.trim().is_empty()) {
        builder.bearer_auth(skey)
    } else {
        builder
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn apply_blocking_request_context(
    builder: reqwest::blocking::RequestBuilder,
    endpoint: &GatewayEndpoint,
) -> reqwest::blocking::RequestBuilder {
    let builder = builder
        .header(PLATFORM_ID_HEADER, endpoint.tenant_scope().platform_id().as_ref())
        .header(COMPANY_ID_HEADER, endpoint.tenant_scope().company_id().as_ref())
        .header(USER_ID_HEADER, endpoint.user_id().as_ref());
    let Some(auth) = endpoint.auth.as_ref() else {
        return builder;
    };

    if let Some(skey) = auth.skey.as_deref().filter(|value| !value.trim().is_empty()) {
        builder.bearer_auth(skey)
    } else {
        builder
    }
}

#[allow(dead_code)]
pub const REQUEST_TIMEOUT_SECS: u64 = 30;

pub fn directory_query(directory: Option<&str>) -> Vec<(String, String)> {
    directory
        .filter(|value| !value.trim().is_empty())
        .map(|value| vec![("directory".to_string(), value.to_string())])
        .unwrap_or_default()
}

pub async fn parse_json_response<T: DeserializeOwned>(
    method: &str,
    endpoint: &GatewayEndpoint,
    path: &str,
    response: reqwest::Response,
) -> Result<T, String> {
    if !response.status().is_success() {
        return Err(response_error(method, endpoint, path, response).await);
    }
    log_request_succeeded(method, endpoint, path);
    response.json().await.map_err(|err| {
        let msg = err.to_string();
        error!(
            target: "vw_gateway_client",
            method = method,
            endpoint = %endpoint.describe(),
            path = path,
            error = %msg,
            "gateway response JSON decode failed"
        );
        msg
    })
}

pub fn log_request_succeeded(method: &str, endpoint: &GatewayEndpoint, path: &str) {
    debug!(
        target: "vw_gateway_client",
        method = method,
        endpoint = %endpoint.describe(),
        path = path,
        "gateway request succeeded"
    );
}

pub async fn response_error(
    method: &str,
    endpoint: &GatewayEndpoint,
    path: &str,
    response: reqwest::Response,
) -> String {
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    let sanitized_body = sanitize_payload(&body);
    if method == "PATCH"
        && path.starts_with("/v1/session/")
        && path.ends_with("/ui/messages")
        && status == reqwest::StatusCode::CONFLICT
        && body.contains("stale session message delta")
    {
        debug!(
            target: "vw_gateway_client",
            method, path, status = %status,
            "gateway session message version conflict"
        );
    } else {
        warn!(
            target: "vw_gateway_client",
            method = method,
            endpoint = %endpoint.describe(),
            path = path,
            status = %status,
            response_body = %sanitized_body,
            "gateway request returned non-success status"
        );
    }
    if sanitized_body.is_empty() {
        format!("gateway request failed: {status}")
    } else {
        format!("gateway request failed: {status} {sanitized_body}")
    }
}

pub fn log_request<B: Serialize>(
    method: &str,
    endpoint: &GatewayEndpoint,
    path: &str,
    query: &[(String, String)],
    body: Option<&B>,
) {
    debug!(
        target: "vw_gateway_client",
        method = method,
        endpoint = %endpoint.describe(),
        path = path,
        query_parameter_count = query.len(),
        body_present = body.is_some(),
        "sending gateway request"
    );
}

#[cfg(not(target_arch = "wasm32"))]
pub fn response_error_blocking(
    method: &str,
    endpoint: &GatewayEndpoint,
    path: &str,
    response: reqwest::blocking::Response,
) -> String {
    let status = response.status();
    let body = response.text().unwrap_or_default();
    let sanitized_body = sanitize_payload(&body);
    if method == "PATCH"
        && path.starts_with("/v1/session/")
        && path.ends_with("/ui/messages")
        && status == reqwest::StatusCode::CONFLICT
        && body.contains("stale session message delta")
    {
        debug!(
            target: "vw_gateway_client",
            method, path, status = %status,
            "gateway session message version conflict"
        );
    } else {
        warn!(
            target: "vw_gateway_client",
            method = method,
            endpoint = %endpoint.describe(),
            path = path,
            status = %status,
            response_body = %sanitized_body,
            "gateway request returned non-success status"
        );
    }
    if sanitized_body.is_empty() {
        format!("gateway request failed: {status}")
    } else {
        format!("gateway request failed: {status} {sanitized_body}")
    }
}

pub fn transport_error(
    method: &str,
    endpoint: &GatewayEndpoint,
    path: &str,
    err: reqwest::Error,
) -> String {
    let mut msg = err.to_string();
    let mut source = std::error::Error::source(&err);
    while let Some(cause) = source {
        use std::fmt::Write;
        let _ = write!(msg, ": {cause}");
        source = cause.source();
    }
    #[cfg(not(target_arch = "wasm32"))]
    let is_unavailable = err.is_connect() || err.is_timeout() || is_gateway_unavailable_error(&msg);
    #[cfg(target_arch = "wasm32")]
    let is_unavailable = err.is_timeout() || is_gateway_unavailable_error(&msg);
    if is_unavailable {
        debug!(
            target: "vw_gateway_client",
            method = method,
            endpoint = %endpoint.describe(),
            path = path,
            error = %msg,
            "gateway transport unavailable"
        );
    } else {
        warn!(
            target: "vw_gateway_client",
            method = method,
            endpoint = %endpoint.describe(),
            path = path,
            error = %msg,
            "gateway transport error"
        );
    }
    msg
}

pub fn is_gateway_unavailable_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    [
        "timed out",
        "timeout",
        "connection refused",
        "connection reset",
        "connection closed",
        "connection aborted",
        "broken pipe",
        "error sending request",
        "error trying to connect",
        "tcp connect error",
        "dns error",
        "operation was canceled",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn sanitize_payload(payload: &str) -> String {
    let payload = payload.trim();
    if payload.is_empty() {
        return String::new();
    }

    let sanitized = match serde_json::from_str::<Value>(payload) {
        Ok(mut value) => {
            sanitize_json_value(&mut value);
            value.to_string()
        }
        Err(_) if contains_sensitive_marker(payload) => REDACTED_VALUE.to_string(),
        Err(_) => payload.to_string(),
    };
    truncate_payload(sanitized)
}

fn sanitize_json_value(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (key, value) in fields {
                if is_sensitive_key(key) {
                    *value = Value::String(REDACTED_VALUE.to_string());
                } else {
                    sanitize_json_value(value);
                }
            }
        }
        Value::Array(values) => {
            for value in values {
                sanitize_json_value(value);
            }
        }
        Value::String(text) => {
            *text = if contains_sensitive_marker(text) {
                REDACTED_VALUE.to_string()
            } else {
                truncate_text(text, SANITIZED_FIELD_MAX_CHARS)
            };
        }
        _ => {}
    }
}

fn is_sensitive_key(key: &str) -> bool {
    let normalized = key
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect::<String>();
    ["skey", "token", "password", "credential", "apikey", "secret", "authorization"]
        .iter()
        .any(|sensitive| normalized.contains(sensitive))
}

fn contains_sensitive_marker(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "skey",
        "token",
        "password",
        "credential",
        "api_key",
        "api-key",
        "apikey",
        "secret",
        "authorization",
        "bearer ",
        "sk-",
        "ghp_",
        "xoxb-",
    ]
    .iter()
    .any(|sensitive| lower.contains(sensitive))
}

fn truncate_payload(payload: String) -> String {
    truncate_text(&payload, SANITIZED_PAYLOAD_MAX_CHARS)
}

fn truncate_text(text: &str, max_chars: usize) -> String {
    let Some((end, _)) = text.char_indices().nth(max_chars) else {
        return text.to_string();
    };
    format!("{}…", &text[..end])
}

#[cfg(test)]
#[path = "http_tests.rs"]
mod http_tests;

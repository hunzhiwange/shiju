//! Target and error contract for Tencent Cloud's Coding Plan.

use axum::http::StatusCode;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

pub const BASE: &str = "https://api.lkeap.cloud.tencent.com/coding/v3";

pub fn valid_key(key: &str) -> bool {
    key.strip_prefix("sk-sp-").is_some_and(|suffix| !suffix.is_empty())
        && key.bytes().all(|byte| byte.is_ascii_graphic())
}

pub(super) async fn error_status(
    mut response: reqwest::Response,
    cancel: &CancellationToken,
) -> Option<StatusCode> {
    const MAX_ERROR_BYTES: usize = 8 * 1024;
    let mut body = Vec::new();
    loop {
        let chunk = tokio::select! {
            biased;
            () = cancel.cancelled() => return Some(StatusCode::REQUEST_TIMEOUT),
            chunk = response.chunk() => chunk.ok()?,
        };
        let Some(chunk) = chunk else { break };
        if body.len() + chunk.len() > MAX_ERROR_BYTES {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    let payload: Value = serde_json::from_slice(&body).ok()?;
    let code = payload.pointer("/error/code").or_else(|| payload.get("code"))?;
    match code.as_u64().or_else(|| code.as_str()?.parse().ok())? {
        20033 => Some(StatusCode::FORBIDDEN),
        20059 => Some(StatusCode::PAYLOAD_TOO_LARGE),
        20097 => Some(StatusCode::TOO_MANY_REQUESTS),
        _ => None,
    }
}

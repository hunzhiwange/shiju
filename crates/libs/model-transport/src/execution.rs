//! Authorized request execution and byte-preserving Chat responses.
use axum::{http::{StatusCode, header}, response::Response};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use crate::credential::CredentialSource;
use crate::upstream;

pub(super) async fn send(
    client: &reqwest::Client,
    url: reqwest::Url,
    mut headers: header::HeaderMap,
    body: &serde_json::Value,
    streaming: bool,
    model_headers: &std::collections::HashMap<String, String>,
    cancel: &CancellationToken,
    credential: CredentialSource<'_>,
    identity: &crate::RelayIdentity,
) -> Result<reqwest::Response, StatusCode> {
    for (name, value) in model_headers {
        let name = header::HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
        if matches!(
            name.as_str(),
            "host"
                | "connection"
                | "content-length"
                | "transfer-encoding"
                | "content-type"
                | "authorization"
                | "x-api-key"
                | "x-goog-api-key"
                | "api-key"
        ) {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let value = header::HeaderValue::from_str(value)
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
        headers.insert(name, value);
    }
    let request = client.post(url.clone()).headers(headers);
    // Keep the total deadline for JSON callers, including subscriptions buffered from SSE.
    let request = if streaming { request } else { request.timeout(upstream::REQUEST_TIMEOUT) };
    #[cfg(not(target_arch = "wasm32"))]
    let request = if credential.codex_quota().is_some() {
        crate::codex_oauth_transport::compressed_request(request, body).await?
    } else {
        request.json(body)
    };
    #[cfg(target_arch = "wasm32")]
    let request = request.json(body);
    let outgoing = request.build().map_err(|_| StatusCode::BAD_GATEWAY)?;
    use crate::relay_diagnostics::{self, Phase, Rejection};
    let response = upstream::execute(client, &url, outgoing, cancel).await.inspect_err(|status| {
        // An HTTP rejection is still a Response here. Err(403) is the target guard.
        let reason = if *status == StatusCode::FORBIDDEN {
            Rejection::UpstreamTarget
        } else {
            Rejection::Send
        };
        relay_diagnostics::reject(identity, Phase::Request, reason, *status);
    })?;
    if !response.status().is_success() {
        relay_diagnostics::reject(identity, Phase::Request, Rejection::UpstreamHttp, response.status());
    }
    if let Some(account) = credential.codex_quota() {
        crate::quota_gate::observe(account.clone(), response.headers());
    }
    Ok(response)
}

pub(super) async fn reject(
    response: reqwest::Response,
    cancel: &CancellationToken,
    request: &serde_json::Value,
    credential: CredentialSource<'_>,
    responses_request: bool,
) -> Result<Response, StatusCode> {
    use axum::response::IntoResponse;
    use model_protocol::responses::UpstreamBadRequest;

    let status = response.status();
    let fallback = if status.is_client_error() { status } else { StatusCode::BAD_GATEWAY };
    let report_reason = responses_request && status == StatusCode::BAD_REQUEST;
    if status.is_server_error() && let Some(subscription) = credential.responses_subscription() {
        tracing::warn!(subscription, status = status.as_u16(), "Subscription upstream returned a server error");
    }
    let subscription = credential.responses_subscription().filter(|_| {
        matches!(
            status,
            StatusCode::BAD_REQUEST
                | StatusCode::UNAUTHORIZED
                | StatusCode::FORBIDDEN
                | StatusCode::UNPROCESSABLE_ENTITY
                | StatusCode::TOO_MANY_REQUESTS
        )
    });
    if credential.is_tencent_coding() || credential.is_tencent_token() {
        return Err(crate::tencent_coding::error_status(response, cancel)
            .await
            .unwrap_or(fallback));
    }
    if !report_reason && subscription.is_none() {
        return Err(fallback);
    }
    let body = tokio::time::timeout(
        Duration::from_secs(2),
        axum::body::to_bytes(upstream::response_body(response, cancel.clone()), 8 * 1024),
    )
    .await;
    let (payload, body_state) = match body {
        Err(_) => (serde_json::Value::Null, "timeout"),
        Ok(Err(_)) => (serde_json::Value::Null, "unreadable_or_oversized"),
        Ok(Ok(bytes)) if bytes.is_empty() => (serde_json::Value::Null, "empty"),
        Ok(Ok(bytes)) => match serde_json::from_slice(&bytes) {
            Ok(payload) => (payload, "json"),
            Err(_) => (serde_json::Value::Null, "non_json"),
        },
    };
    let mut codes = [
        &payload["error"]["code"],
        &payload["detail"]["code"],
        &payload["detail"],
        &payload["code"],
    ]
    .into_iter()
    .filter_map(serde_json::Value::as_str);
    if let Some(subscription) = subscription {
        log_subscription_rejection(status, &payload, codes.clone(), request, subscription, body_state);
    }
    if report_reason {
        let reason = codes.find_map(UpstreamBadRequest::from_code).or_else(|| {
            credential.codex_quota().map(|_| crate::codex_oauth_transport::rejection(&payload))
        });
        if let Some(reason) = reason {
            let mut rejection = status.into_response();
            rejection.extensions_mut().insert(reason);
            return Ok(rejection);
        }
    }
    Err(fallback)
}

fn log_subscription_rejection<'a>(
    status: StatusCode,
    payload: &serde_json::Value,
    mut codes: impl Iterator<Item = &'a str>,
    request: &serde_json::Value,
    subscription: &str,
    body_state: &str,
) {
    // Provider error messages and nested parameter names can echo request data.
    let code = codes
        .find(|code| {
            matches!(
                *code,
                "context_length_exceeded"
                    | "invalid_function_parameters"
                    | "invalid_json"
                    | "invalid_type"
                    | "invalid_value"
                    | "missing_required_parameter"
                    | "model_not_found"
                    | "subscription_sharing_invalid_user"
                    | "subscription_sharing_route_not_supported"
                    | "subscription_sharing_unsupported_capability"
                    | "subscription_sharing_usage_limit_exceeded"
                    | "subscription_sharing_usage_unavailable"
                    | "subscription_sharing_user_not_eligible"
                    | "subscription_sharing_user_unavailable"
                    | "subscription_sharing_workplace_individual_usage_limit_exceeded"
                    | "chatpass_v2_scope_not_authorized"
                    | "chatpass_v2_invalid_authorization_context"
                    | "unknown_parameter"
                    | "unsupported_parameter"
                    | "unsupported_value"
            )
        })
        .unwrap_or("unknown");
    let field = payload["error"]["param"]
        .as_str()
        .and_then(|param| param.split(['.', '[']).next())
        .filter(|field| {
            matches!(
                *field,
                "include"
                    | "input"
                    | "instructions"
                    | "max_output_tokens"
                    | "model"
                    | "parallel_tool_calls"
                    | "prompt_cache_key"
                    | "reasoning"
                    | "store"
                    | "stream"
                    | "text"
                    | "tool_choice"
                    | "tools"
            )
        })
        .unwrap_or("unknown");
    tracing::warn!(
        subscription,
        status = status.as_u16(),
        body_state,
        error_code = code,
        request_field = field,
        input_items = request["input"].as_array().map_or(0, Vec::len),
        tool_entries = request["tools"].as_array().map_or(0, Vec::len),
        has_instructions = request.get("instructions").is_some(),
        has_reasoning = request.get("reasoning").is_some(),
        "Subscription Responses request rejected by upstream"
    );
}

pub(super) async fn messages_responses(
    upstream_response: reqwest::Response,
    model: String,
    streaming: bool,
    upstream_streaming: bool,
    cancel: CancellationToken,
    search: model_protocol::hosted_search::Search,
) -> Result<Response, StatusCode> {
    use axum::body::{Body, to_bytes};
    let mut response = Response::builder().status(upstream_response.status());
    if let Some(content_type) = upstream_response.headers().get(header::CONTENT_TYPE) {
        response = response.header(header::CONTENT_TYPE, content_type);
    }
    let body = upstream::response_body(upstream_response, cancel.clone());
    if streaming {
        let response = response.body(body).map_err(|_| StatusCode::BAD_GATEWAY)?;
        return model_protocol::messages_responses_stream::with_search(
            response, model, cancel, search,
        )
        .await;
    }

    let message = if upstream_streaming {
        let response = response.body(body).map_err(|_| StatusCode::BAD_GATEWAY)?;
        model_protocol::messages_responses_stream::collect(response, model, cancel, search).await?
    } else {
        const LIMIT: usize = 4 * 1024 * 1024;
        let bytes = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(StatusCode::REQUEST_TIMEOUT),
            bytes = to_bytes(body, LIMIT) => bytes.map_err(|_| StatusCode::BAD_GATEWAY)?,
        };
        let value = serde_json::from_slice(&bytes).map_err(|_| StatusCode::BAD_GATEWAY)?;
        model_protocol::messages_responses_result::with_search(&value, &model, &search)?
    };
    Response::builder()
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(message.to_string()))
        .map_err(|_| StatusCode::BAD_GATEWAY)
}

pub fn chat_response(
    response: reqwest::Response,
    streaming: bool,
    cancel: CancellationToken,
) -> Result<Response, StatusCode> {
    if streaming
        && !response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("text/event-stream"))
    {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let mut result = Response::builder().status(response.status());
    if let Some(content_type) = response.headers().get(header::CONTENT_TYPE) {
        result = result.header(header::CONTENT_TYPE, content_type);
    }
    // Preserve SSE deltas, parallel call indexes, finish reasons and usage byte-for-byte.
    let body = upstream::response_body(response, cancel.clone());
    let body = if streaming {
        crate::stream_observer::validated_body(
            body,
            model_protocol::generation::GenerationProtocol::Chat,
            cancel,
        )
    } else {
        body
    };
    result.body(body).map_err(|_| StatusCode::BAD_GATEWAY)
}

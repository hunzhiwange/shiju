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
    let outgoing = client
        .post(url.clone())
        .headers(headers)
        .json(body)
        .build()
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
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
    if !response.status().is_success() {
        // Keep authentication, access and request failures distinguishable from
        // transient provider failures without exposing upstream bodies or headers.
        let status = response.status();
        let fallback = if status.is_client_error() { status } else { StatusCode::BAD_GATEWAY };
        if matches!(
            status,
            StatusCode::BAD_REQUEST
                | StatusCode::UNAUTHORIZED
                | StatusCode::FORBIDDEN
                | StatusCode::UNPROCESSABLE_ENTITY
                | StatusCode::TOO_MANY_REQUESTS
        ) && let Some(subscription) = credential.responses_subscription()
        {
            log_subscription_rejection(response, cancel, body, subscription).await;
            return Err(fallback);
        }
        if credential.is_tencent_coding() || credential.is_tencent_token() {
            return Err(crate::tencent_coding::error_status(response, cancel)
                .await
                .unwrap_or(fallback));
        }
        return Err(fallback);
    }
    Ok(response)
}

async fn log_subscription_rejection(
    response: reqwest::Response,
    cancel: &CancellationToken,
    request: &serde_json::Value,
    subscription: &str,
) {
    let status = response.status().as_u16();
    let payload = tokio::time::timeout(
        Duration::from_millis(250),
        axum::body::to_bytes(upstream::response_body(response, cancel.clone()), 8 * 1024),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .and_then(|body| serde_json::from_slice::<serde_json::Value>(&body).ok());
    let error = payload.as_ref().and_then(|body| body.get("error"));
    // Provider error messages and nested parameter names can echo request data.
    let code = payload
        .as_ref()
        .into_iter()
        .flat_map(|value| [&value["error"]["code"], &value["detail"]["code"], &value["detail"], &value["code"]])
        .filter_map(serde_json::Value::as_str)
        .find(|code| {
            matches!(
                *code,
                "context_length_exceeded"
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
    let field = error
        .and_then(|error| error["param"].as_str())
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
        status,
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

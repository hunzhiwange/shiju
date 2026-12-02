//! Authorized request execution and byte-preserving Chat responses.
use axum::{http::{StatusCode, header}, response::Response};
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
    let response = upstream::execute(client, &url, outgoing, cancel).await?;
    if let Some(account) = credential.codex_quota() {
        crate::quota_gate::observe(account.clone(), response.headers());
    }
    if !response.status().is_success() {
        // Keep authentication, access and request failures distinguishable from
        // transient provider failures without exposing upstream bodies or headers.
        let status = response.status();
        let fallback = if status.is_client_error() { status } else { StatusCode::BAD_GATEWAY };
        if credential.is_tencent_coding() || credential.is_tencent_token() {
            return Err(crate::tencent_coding::error_status(response, cancel)
                .await
                .unwrap_or(fallback));
        }
        return Err(fallback);
    }
    Ok(response)
}

pub(super) async fn messages_responses(
    upstream_response: reqwest::Response,
    model: String,
    streaming: bool,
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

    const LIMIT: usize = 4 * 1024 * 1024;
    let bytes = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(StatusCode::REQUEST_TIMEOUT),
        bytes = to_bytes(body, LIMIT) => bytes.map_err(|_| StatusCode::BAD_GATEWAY)?,
    };
    let value = serde_json::from_slice(&bytes).map_err(|_| StatusCode::BAD_GATEWAY)?;
    let message = model_protocol::messages_responses_result::with_search(&value, &model, &search)?;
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

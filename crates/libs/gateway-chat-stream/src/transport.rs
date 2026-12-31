use crate::sse::*;
use crate::types::*;
use gateway_endpoint::GatewayEndpoint;
use tracing::{debug, error, info};

const CHAT_STREAM_PATH: &str = "/v1/chat/stream";

fn chat_stream_path(body: &GatewayChatStreamRequest) -> Result<&'static str, String> {
    match body.collaboration()? {
        Some(_) => Ok("/v1/chat/collaboration/stream"),
        None => Ok(CHAT_STREAM_PATH),
    }
}

pub(crate) fn stream_http_failure_message(status: impl std::fmt::Display, body: &str) -> String {
    let status_text = status.to_string();
    let body = body.trim();
    let is_payload_too_large = status_text.starts_with("413")
        || body.contains("length limit exceeded")
        || body.to_ascii_lowercase().contains("payload too large");
    if is_payload_too_large {
        return "请求内容过大（图片或会话历史超出网关限制），请压缩图片、减少附件数量或开启新会话后重试"
            .to_string();
    }
    if body.is_empty() {
        format!("gateway stream failed: {status_text}")
    } else {
        format!("gateway stream failed: {status_text} {body}")
    }
}

pub async fn stream_json_sse(
    endpoint: &GatewayEndpoint,
    path: &str,
    query: &[(String, String)],
    mut on_event: impl FnMut(GatewayJsonSseEvent) -> bool,
) -> Result<GatewayStreamAttemptResult, String> {
    use futures_util::StreamExt;

    use gateway_http::{apply_request_context, log_request, response_error, transport_error};

    log_request::<serde_json::Value>("GET", endpoint, path, query, None);
    let client = gateway_http::pooled_streaming_client(endpoint.is_loopback())?;
    let request = client.get(format!("{}{}", endpoint.base_url(), path)).query(query);
    #[cfg(not(target_arch = "wasm32"))]
    let request = request.timeout(std::time::Duration::from_secs(STREAM_REQUEST_TIMEOUT_SECS));
    let request = apply_request_context(request, endpoint);
    let response =
        request.send().await.map_err(|error| transport_error("GET", endpoint, path, error))?;
    if !response.status().is_success() {
        return Err(response_error("GET", endpoint, path, response).await);
    }

    let mut bytes_stream = response.bytes_stream();
    let mut buffer = SseFrameBuffer::new();
    while let Some(chunk) = bytes_stream.next().await {
        let chunk = chunk.map_err(|error| error.to_string())?;
        buffer.extend_from_slice(&chunk);
        while let Some(raw_bytes) = buffer.next_frame_bytes() {
            let raw_frame = String::from_utf8_lossy(raw_bytes);
            let Some(frame) = parse_sse_frame_borrowed(&raw_frame)? else {
                continue;
            };
            let event_name = raw_frame
                .lines()
                .filter_map(|line| line.trim_end_matches('\r').strip_prefix("event:"))
                .map(str::trim)
                .find(|value| !value.is_empty())
                .map(ToOwned::to_owned);
            let data = serde_json::from_str(&frame.data).map_err(|error| error.to_string())?;
            if !on_event(GatewayJsonSseEvent { id: frame.id, event: event_name, data }) {
                return Ok(GatewayStreamAttemptResult::CallerStopped);
            }
        }
        buffer.compact();
    }
    Ok(GatewayStreamAttemptResult::Incomplete)
}

pub async fn stream_chat(
    endpoint: &GatewayEndpoint,
    directory: Option<&str>,
    body: &GatewayChatStreamRequest,
    on_event: impl FnMut(GatewayChatStreamEvent) -> bool,
) -> Result<(), String> {
    stream_chat_inner(endpoint, directory, body, None, on_event).await
}

pub async fn stream_chat_resumable(
    endpoint: &GatewayEndpoint,
    directory: Option<&str>,
    body: &GatewayChatStreamRequest,
    resume: &GatewayStreamResume,
    on_event: impl FnMut(GatewayStreamEvent<GatewayChatStreamEvent>) -> bool,
) -> Result<GatewayStreamAttemptResult, String> {
    stream_chat_resumable_with_headers(
        endpoint,
        directory,
        body,
        resume,
        Default::default(),
        on_event,
    )
    .await
}

pub async fn stream_chat_resumable_with_headers(
    endpoint: &GatewayEndpoint,
    directory: Option<&str>,
    body: &GatewayChatStreamRequest,
    resume: &GatewayStreamResume,
    headers: reqwest::header::HeaderMap,
    on_event: impl FnMut(GatewayStreamEvent<GatewayChatStreamEvent>) -> bool,
) -> Result<GatewayStreamAttemptResult, String> {
    stream_chat_attempt(endpoint, directory, body, Some(resume), None, headers, on_event).await
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn stream_chat_with_idle_timeout(
    endpoint: &GatewayEndpoint,
    directory: Option<&str>,
    body: &GatewayChatStreamRequest,
    idle_timeout: std::time::Duration,
    on_event: impl FnMut(GatewayChatStreamEvent) -> bool,
) -> Result<(), String> {
    stream_chat_inner(endpoint, directory, body, Some(idle_timeout), on_event).await
}

async fn stream_chat_inner(
    endpoint: &GatewayEndpoint,
    directory: Option<&str>,
    body: &GatewayChatStreamRequest,
    idle_timeout: Option<std::time::Duration>,
    mut on_event: impl FnMut(GatewayChatStreamEvent) -> bool,
) -> Result<(), String> {
    stream_chat_attempt(
        endpoint,
        directory,
        body,
        None,
        idle_timeout,
        Default::default(),
        |event| on_event(event.event),
    )
    .await
    .map(|_| ())
}

async fn stream_chat_attempt(
    endpoint: &GatewayEndpoint,
    directory: Option<&str>,
    body: &GatewayChatStreamRequest,
    resume: Option<&GatewayStreamResume>,
    idle_timeout: Option<std::time::Duration>,
    headers: reqwest::header::HeaderMap,
    mut on_event: impl FnMut(GatewayStreamEvent<GatewayChatStreamEvent>) -> bool,
) -> Result<GatewayStreamAttemptResult, String> {
    use futures_util::StreamExt;

    use gateway_http::{apply_request_context, directory_query, log_request, transport_error};

    let scoped_headers = !headers.is_empty();
    if scoped_headers && (cfg!(target_arch = "wasm32") || !endpoint.is_loopback()) {
        return Err("员工聊天需要本机网关".into());
    }
    let base_url = endpoint.base_url();
    #[cfg(any(unix, windows))]
    let (base_url, headers) = match gateway_http::local_media::request(endpoint) {
        Some((address, value)) => {
            let mut headers = headers;
            headers.insert(gateway_http::local_media::HEADER, value);
            (format!("http://{address}"), headers)
        }
        None => (base_url, headers),
    };
    let scoped_headers = !headers.is_empty();
    let path = chat_stream_path(body)?;
    log_request("POST", endpoint, path, &directory_query(directory), Some(body));

    let client = if !scoped_headers && path == CHAT_STREAM_PATH {
        gateway_http::pooled_streaming_client(endpoint.is_loopback())?
    } else {
        gateway_http::pooled_restricted_streaming_client(endpoint.is_loopback())?
    };
    let mut request = client.post(format!("{base_url}{path}")).json(body);
    #[cfg(not(target_arch = "wasm32"))]
    {
        request = request.timeout(std::time::Duration::from_secs(STREAM_REQUEST_TIMEOUT_SECS));
    }
    if let Some(directory) = directory.filter(|value| !value.trim().is_empty()) {
        request = request.query(&[("directory", directory)]);
    }
    if let Some(resume) = resume {
        request = apply_stream_resume(request, resume);
    }
    request = apply_request_context(request.headers(headers), endpoint);

    let response =
        request.send().await.map_err(|err| transport_error("POST", endpoint, path, err))?;
    if !response.status().is_success() {
        let status = response.status();
        let body =
            if scoped_headers { String::new() } else { response.text().await.unwrap_or_default() };
        error!(
            target: "vw_gateway_client",
            method = "POST",
            endpoint = %endpoint.describe(),
            path,
            status = %status,
            response_body = %(if path == CHAT_STREAM_PATH { body.trim() } else { "" }),
            "gateway stream request failed"
        );
        return Err(stream_http_failure_message(status, &body));
    }

    info!(
        target: "vw_gateway_client",
        method = "POST",
        endpoint = %endpoint.describe(),
        path,
        "gateway stream connected"
    );

    let mut bytes_stream = response.bytes_stream();
    let mut sse_buffer = SseFrameBuffer::new();
    let mut last_delivered_id = resume.and_then(|resume| resume.last_event_id).unwrap_or(0);

    loop {
        #[cfg(not(target_arch = "wasm32"))]
        let next_chunk = if let Some(timeout) = idle_timeout {
            tokio::time::timeout(timeout, bytes_stream.next()).await.map_err(|_| {
                format!("gateway stream idle timeout after {timeout:?} without response")
            })?
        } else {
            bytes_stream.next().await
        };
        #[cfg(target_arch = "wasm32")]
        let next_chunk = {
            let _ = idle_timeout;
            bytes_stream.next().await
        };
        let Some(chunk) = next_chunk else {
            break;
        };
        let chunk = chunk.map_err(|err| err.to_string())?;
        sse_buffer.extend_from_slice(&chunk);

        while let Some(raw_bytes) = sse_buffer.next_frame_bytes() {
            let raw_frame = String::from_utf8_lossy(raw_bytes);
            let Some(frame) = parse_sse_frame_borrowed(&raw_frame)? else {
                continue;
            };
            let id = required_event_id(frame.id, resume.is_some())?;
            if resume.is_some() {
                if id <= last_delivered_id {
                    continue;
                }
                last_delivered_id = id;
            }

            let event = parse_stream_event_str(&frame.data)?;
            debug!(
                target: "vw_gateway_client",
                endpoint = %endpoint.describe(),
                path,
                event_type = %event_name(&event),
                "gateway stream event"
            );
            let event_type = event_name(&event);
            let terminal_event = is_terminal_stream_event(&event);
            if !on_event(GatewayStreamEvent { id, event }) {
                info!(
                    target: "vw_gateway_client",
                    endpoint = %endpoint.describe(),
                    path,
                    reason = "consumer requested stop",
                    terminal_event = event_type,
                    "gateway stream finished"
                );
                return Ok(GatewayStreamAttemptResult::CallerStopped);
            }
            if terminal_event {
                info!(
                    target: "vw_gateway_client",
                    endpoint = %endpoint.describe(),
                    path,
                    reason = "terminal event",
                    terminal_event = event_type,
                    "gateway stream finished"
                );
                return Ok(GatewayStreamAttemptResult::Terminated);
            }
        }
        sse_buffer.compact();
    }

    info!(
        target: "vw_gateway_client",
        endpoint = %endpoint.describe(),
        path,
        reason = "server closed stream",
        "gateway stream finished"
    );

    Ok(GatewayStreamAttemptResult::Incomplete)
}

#[cfg(not(target_arch = "wasm32"))]
fn pooled_blocking_stream_client(
    is_loopback: bool,
    restricted: bool,
) -> Result<reqwest::blocking::Client, String> {
    use std::sync::OnceLock;

    static REMOTE: OnceLock<Result<reqwest::blocking::Client, String>> = OnceLock::new();
    static LOOPBACK: OnceLock<Result<reqwest::blocking::Client, String>> = OnceLock::new();
    static RESTRICTED_REMOTE: OnceLock<Result<reqwest::blocking::Client, String>> = OnceLock::new();
    static RESTRICTED_LOOPBACK: OnceLock<Result<reqwest::blocking::Client, String>> =
        OnceLock::new();

    let slot = match (is_loopback, restricted) {
        (false, false) => &REMOTE,
        (true, false) => &LOOPBACK,
        (false, true) => &RESTRICTED_REMOTE,
        (true, true) => &RESTRICTED_LOOPBACK,
    };
    slot.get_or_init(|| {
        let builder = reqwest::blocking::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(STREAM_CONNECT_TIMEOUT_SECS));
        let builder = if is_loopback { builder.no_proxy() } else { builder };
        let builder = if restricted {
            builder.redirect(reqwest::redirect::Policy::none()).retry(reqwest::retry::never())
        } else {
            builder
        };
        builder.build().map_err(|err| err.to_string())
    })
    .clone()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn stream_chat_blocking(
    endpoint: &GatewayEndpoint,
    directory: Option<&str>,
    body: &GatewayChatStreamRequest,
    mut on_event: impl FnMut(GatewayChatStreamEvent) -> bool,
) -> Result<(), String> {
    use std::io::Read;

    use gateway_http::{
        apply_blocking_request_context, directory_query, log_request, transport_error,
    };

    let path = chat_stream_path(body)?;
    log_request("POST", endpoint, path, &directory_query(directory), Some(body));
    let client = pooled_blocking_stream_client(endpoint.is_loopback(), path != CHAT_STREAM_PATH)?;
    let mut request = client
        .post(format!("{}{}", endpoint.base_url(), path))
        .timeout(std::time::Duration::from_secs(STREAM_REQUEST_TIMEOUT_SECS))
        .json(body);
    if let Some(directory) = directory.filter(|value| !value.trim().is_empty()) {
        request = request.query(&[("directory", directory)]);
    }
    request = apply_blocking_request_context(request, endpoint);

    let response = request.send().map_err(|err| transport_error("POST", endpoint, path, err))?;
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().unwrap_or_default();
        error!(
            target: "vw_gateway_client",
            method = "POST",
            endpoint = %endpoint.describe(),
            path,
            status = %status,
            response_body = %(if path == CHAT_STREAM_PATH { body.trim() } else { "" }),
            "gateway stream request failed"
        );
        return Err(stream_http_failure_message(status, &body));
    }

    info!(
        target: "vw_gateway_client",
        method = "POST",
        endpoint = %endpoint.describe(),
        path,
        "gateway stream connected"
    );

    let mut reader = response;
    let mut chunk = [0_u8; 4096];
    let mut sse_buffer = SseFrameBuffer::new();

    loop {
        let bytes_read = reader.read(&mut chunk).map_err(|err| err.to_string())?;
        if bytes_read == 0 {
            break;
        }

        sse_buffer.extend_from_slice(&chunk[..bytes_read]);

        while let Some(raw_bytes) = sse_buffer.next_frame_bytes() {
            let raw_frame = String::from_utf8_lossy(raw_bytes);
            let payload = extract_sse_data(&raw_frame);
            if payload.is_empty() {
                continue;
            }

            let event = parse_stream_event_str(&payload)?;
            debug!(
                target: "vw_gateway_client",
                endpoint = %endpoint.describe(),
                path,
                event_type = %event_name(&event),
                "gateway stream event"
            );
            let event_type = event_name(&event);
            let terminal_event = is_terminal_stream_event(&event);
            if !on_event(event) {
                info!(
                    target: "vw_gateway_client",
                    endpoint = %endpoint.describe(),
                    path,
                    reason = "consumer requested stop",
                    terminal_event = event_type,
                    "gateway stream finished"
                );
                return Ok(());
            }
            if terminal_event {
                info!(
                    target: "vw_gateway_client",
                    endpoint = %endpoint.describe(),
                    path,
                    reason = "terminal event",
                    terminal_event = event_type,
                    "gateway stream finished"
                );
                return Ok(());
            }
        }
        sse_buffer.compact();
    }

    info!(
        target: "vw_gateway_client",
        endpoint = %endpoint.describe(),
        path,
        reason = "server closed stream",
        "gateway stream finished"
    );

    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn stream_chat_blocking_with_idle_timeout(
    endpoint: &GatewayEndpoint,
    directory: Option<&str>,
    body: &GatewayChatStreamRequest,
    idle_timeout: std::time::Duration,
    on_event: impl FnMut(GatewayChatStreamEvent) -> bool,
) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| err.to_string())?;
    runtime.block_on(stream_chat_with_idle_timeout(
        endpoint,
        directory,
        body,
        idle_timeout,
        on_event,
    ))
}

pub fn apply_stream_resume(
    mut request: reqwest::RequestBuilder,
    resume: &GatewayStreamResume,
) -> reqwest::RequestBuilder {
    request = request.header(STREAM_REQUEST_ID_HEADER, &resume.request_id);
    if let Some(last_event_id) = resume.last_event_id {
        request = request.header(LAST_EVENT_ID_HEADER, last_event_id);
    }
    request
}

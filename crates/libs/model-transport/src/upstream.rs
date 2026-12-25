use axum::{
    body::Body,
    http::{StatusCode, header},
};
use futures_util::StreamExt;
use tokio_util::sync::CancellationToken;

pub use model_http_client::{
    CONNECT_TIMEOUT, REQUEST_TIMEOUT, upstream_http_client, upstream_http_client_builder,
    upstream_http_client_builder_without_total_timeout,
};

pub async fn execute(
    client: &reqwest::Client,
    authorized_target: &reqwest::Url,
    request: reqwest::Request,
    cancel: &CancellationToken,
) -> Result<reqwest::Response, StatusCode> {
    execute_classified(client, authorized_target, request, cancel).await.map_err(ExecuteError::status)
}

#[derive(Clone, Copy)]
pub(super) enum ExecuteError {
    Status(StatusCode),
    #[cfg(not(target_arch = "wasm32"))]
    ConnectionFailed { transient: bool },
}

impl ExecuteError {
    pub(super) fn status(self) -> StatusCode {
        match self {
            Self::Status(status) => status,
            #[cfg(not(target_arch = "wasm32"))]
            Self::ConnectionFailed { .. } => StatusCode::BAD_GATEWAY,
        }
    }
}

impl From<StatusCode> for ExecuteError {
    fn from(status: StatusCode) -> Self {
        Self::Status(status)
    }
}

// reqwest 0.13.4 exposes connect/timeout flags but no DNS or tunnel flag.
// Only emit fixed categories, never the source text (which may contain URLs).
#[cfg(not(target_arch = "wasm32"))]
fn failure_kind(error: &(dyn std::error::Error + 'static)) -> &'static str {
    let mut source = Some(error);
    while let Some(cause) = source {
        let message = cause.to_string();
        if message.starts_with("dns error") || message.starts_with("failed to lookup address") {
            return "dns";
        }
        if message.starts_with("tunnel error: proxy authorization required") {
            return "proxy_auth";
        }
        if message.starts_with("tunnel error:") {
            return "proxy_tunnel";
        }
        if message.starts_with("invalid peer certificate") {
            return "tls_certificate";
        }
        if let Some(io) = cause.downcast_ref::<std::io::Error>() {
            use std::io::ErrorKind;
            match io.kind() {
                ErrorKind::ConnectionRefused => return "refused",
                ErrorKind::ConnectionReset => return "reset",
                ErrorKind::TimedOut => return "timeout",
                ErrorKind::UnexpectedEof => return "unexpected_eof",
                ErrorKind::NetworkUnreachable | ErrorKind::HostUnreachable => return "unreachable",
                _ => {}
            }
        }
        source = cause.source();
    }
    "other"
}

pub(super) async fn execute_classified(
    client: &reqwest::Client,
    authorized_target: &reqwest::Url,
    request: reqwest::Request,
    cancel: &CancellationToken,
) -> Result<reqwest::Response, ExecuteError> {
    validate_target(authorized_target, &request)?;
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(StatusCode::REQUEST_TIMEOUT.into()),
        response = client.execute(request) => response.map_err(|error| {
            #[cfg(not(target_arch = "wasm32"))]
            let kind = failure_kind(&error);
            #[cfg(target_arch = "wasm32")]
            let kind = "other";
            tracing::warn!(
                kind,
                timeout = error.is_timeout(),
                request = error.is_request(),
                "Model upstream transport failed before response headers"
            );
            #[cfg(not(target_arch = "wasm32"))]
            if error.is_connect() {
                return ExecuteError::ConnectionFailed {
                    transient: !matches!(kind, "tls_certificate" | "proxy_auth"),
                };
            }
            StatusCode::BAD_GATEWAY.into()
        }),
    }
}

pub fn validate_target(
    authorized_target: &reqwest::Url,
    request: &reqwest::Request,
) -> Result<(), StatusCode> {
    if request.url() != authorized_target || request.headers().contains_key(header::HOST) {
        return Err(StatusCode::FORBIDDEN);
    }
    if !matches!(authorized_target.scheme(), "http" | "https")
        || !authorized_target.username().is_empty()
        || authorized_target.password().is_some()
        || authorized_target.fragment().is_some()
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    Ok(())
}

pub fn response_body(response: reqwest::Response, cancel: CancellationToken) -> Body {
    Body::from_stream(futures_util::stream::unfold(
        (response.bytes_stream(), cancel),
        |(mut stream, cancel)| async move {
            tokio::select! {
                biased;
                () = cancel.cancelled() => None,
                next = stream.next() => next.map(|value| {
                    let chunk = value.map_err(|_| std::io::Error::other("upstream stream failed"));
                    (chunk, (stream, cancel))
                }),
            }
        },
    ))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "upstream_tests.rs"]
mod tests;

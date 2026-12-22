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
    ConnectionFailed,
}

impl ExecuteError {
    pub(super) fn status(self) -> StatusCode {
        match self {
            Self::Status(status) => status,
            #[cfg(not(target_arch = "wasm32"))]
            Self::ConnectionFailed => StatusCode::BAD_GATEWAY,
        }
    }
}

impl From<StatusCode> for ExecuteError {
    fn from(status: StatusCode) -> Self {
        Self::Status(status)
    }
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
            tracing::warn!(
                timeout = error.is_timeout(),
                request = error.is_request(),
                "Model upstream transport failed before response headers"
            );
            #[cfg(not(target_arch = "wasm32"))]
            if error.is_connect() {
                return ExecuteError::ConnectionFailed;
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

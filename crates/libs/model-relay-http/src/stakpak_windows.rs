//! Host-owned Chat transport for the offline Stakpak Windows ACP process.
//!
//! This is a private stdio extension, not a network endpoint or capability ad.
//! The owner must bind it to one LPAC launch and close it on prompt cancellation.
use super::*;
use futures_util::{Stream, StreamExt};
use serde_json::{Value, json};
use std::pin::Pin;

const CHUNK_LIMIT: usize = 16 * 1024;
type DataStream = Pin<Box<dyn Stream<Item = Result<Bytes, axum::Error>> + Send>>;

struct Active {
    id: u64,
    stream: DataStream,
    remainder: Bytes,
}

/// Reuses the production HTTP handler in memory: no listener, URL, token or
/// supplier credential crosses into the child. Its backend still revalidates
/// connection revision, identity, authorization, routing and revocation.
pub struct StakpakStdioRelay {
    state: Arc<ServerState>,
    active: Option<Active>,
    generation: u64,
}

impl StakpakStdioRelay {
    pub fn new(
        binding: Arc<RelayBinding>,
        backend: Arc<dyn RelayBackend>,
        host: Arc<dyn RelayHost>,
    ) -> anyhow::Result<Self> {
        Self::for_agent(binding, backend, host, ":stakpak")
    }

    pub fn new_mimo(
        binding: Arc<RelayBinding>, backend: Arc<dyn RelayBackend>, host: Arc<dyn RelayHost>,
    ) -> anyhow::Result<Self> {
        Self::for_agent(binding, backend, host, ":mimo-code")
    }

    pub fn new_omp(
        binding: Arc<RelayBinding>, backend: Arc<dyn RelayBackend>, host: Arc<dyn RelayHost>,
    ) -> anyhow::Result<Self> {
        Self::for_agent(binding, backend, host, ":omp")
    }

    fn for_agent(
        binding: Arc<RelayBinding>, backend: Arc<dyn RelayBackend>, host: Arc<dyn RelayHost>, suffix: &str,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(binding.identity().session.ends_with(suffix), "model pipe binding mismatch");
        anyhow::ensure!(
            binding.accepts(binding.bearer_token(), binding.identity()),
            "inactive binding"
        );
        Ok(Self {
            state: Arc::new(ServerState {
                vtcode_catalog: Vec::new(),
                vtcode_isolated_workspace: false,
                binding,
                backend,
                host,
                capacity: Arc::new(Semaphore::new(1)),
                control_capacity: Arc::new(Semaphore::new(1)),
                rate: parking_lot::Mutex::new((Instant::now(), 0)),
                aionrs_mcp: Arc::new(std::sync::OnceLock::new()),
                claude_responses_effort: Arc::new(parking_lot::Mutex::new(None)),
            }),
            active: None,
            generation: 0,
        })
    }

    /// Cancellation drops the response guard, cancelling the upstream stream.
    /// This does not revoke a binding owned by the enclosing launch profile.
    pub fn cancel(&mut self) {
        self.active.take();
    }

    /// Only the dedicated LPAC stdio dispatcher may call this method. Errors
    /// contain fixed text, never a request body, response body or credentials.
    pub async fn request(&mut self, params: Value) -> Result<Value, StatusCode> {
        if !self
            .state
            .binding
            .accepts(self.state.binding.bearer_token(), self.state.binding.identity())
        {
            self.cancel();
            return Err(StatusCode::UNAUTHORIZED);
        }
        let object = params.as_object().ok_or(StatusCode::BAD_REQUEST)?;
        match object.get("op").and_then(Value::as_str) {
            Some("cancel") if object.len() == 1 => {
                self.cancel();
                Ok(json!({"closed": true}))
            }
            Some("open") if object.len() == 2 && object.contains_key("request") => {
                if self.active.is_some() {
                    return Err(StatusCode::CONFLICT);
                }
                let body = &object["request"];
                if body.get("stream") != Some(&Value::Bool(true)) {
                    return Err(StatusCode::BAD_REQUEST);
                }
                let body = serde_json::to_vec(body).map_err(|_| StatusCode::BAD_REQUEST)?;
                if body.len() > BODY_LIMIT {
                    return Err(StatusCode::PAYLOAD_TOO_LARGE);
                }
                self.generation = self.generation.checked_add(1).ok_or(StatusCode::CONFLICT)?;
                let request = Request::builder()
                    .method("POST")
                    .uri("/v1/chat/completions")
                    .header(
                        "authorization",
                        format!("Bearer {}", self.state.binding.bearer_token()),
                    )
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                let response = handle(State(self.state.clone()), request).await;
                if !response.status().is_success() {
                    return Err(response.status());
                }
                if !response
                    .headers()
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|v| v.split(';').next() == Some("text/event-stream"))
                {
                    return Err(StatusCode::BAD_GATEWAY);
                }
                self.active = Some(Active {
                    id: self.generation,
                    stream: Box::pin(response.into_body().into_data_stream()),
                    remainder: Bytes::new(),
                });
                Ok(json!({"stream": self.generation}))
            }
            Some(op @ ("read" | "close")) if object.len() == 2 => {
                let id =
                    object.get("stream").and_then(Value::as_u64).ok_or(StatusCode::BAD_REQUEST)?;
                if self.active.as_ref().is_none_or(|active| active.id != id) {
                    return Err(StatusCode::CONFLICT);
                }
                if op == "close" {
                    self.cancel();
                    return Ok(json!({"closed": true}));
                }
                // Take ownership across awaits: dropping a cancelled request
                // future also drops the upstream response and its request guard.
                let mut active = self.active.take().unwrap();
                while active.remainder.is_empty() {
                    match active.stream.next().await {
                        Some(Ok(bytes)) => active.remainder = bytes,
                        Some(Err(_)) => return Err(StatusCode::BAD_GATEWAY),
                        None => return Ok(json!({"eof": true})),
                    }
                }
                let length = active.remainder.len().min(CHUNK_LIMIT);
                let data = active.remainder.split_to(length);
                self.active = Some(active);
                Ok(json!({"data": data.as_ref()}))
            }
            _ => Err(StatusCode::BAD_REQUEST),
        }
    }
}

#[cfg(test)]
#[path = "stakpak_windows_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mimo_windows_tests.rs"]
mod mimo_tests;

#[cfg(test)]
#[path = "omp_windows_tests.rs"]
mod omp_tests;

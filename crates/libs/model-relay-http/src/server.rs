use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    extract::{Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use model_protocol::responses::{UpstreamBadRequest, UpstreamConnectionFailed};
use model_protocols::ModelProtocol as GenerationProtocol;
use model_transport::{RelayBinding, RelayIdentity, upstream::REQUEST_TIMEOUT};
use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    net::TcpListener,
    sync::{OwnedSemaphorePermit, Semaphore},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

pub const BODY_LIMIT: usize = 4 * 1024 * 1024;
const STREAM_IDLE_TIMEOUT: Duration = Duration::from_secs(300);

pub struct RelayRequest {
    pub path: &'static str,
    pub body: Bytes,
    pub claude_responses_effort: Option<String>,
}

#[async_trait::async_trait]
pub trait RelayBackend: Send + Sync + 'static {
    async fn execute(
        &self,
        identity: &RelayIdentity,
        request: RelayRequest,
        cancel: CancellationToken,
    ) -> Result<Response, StatusCode>;
}

#[async_trait::async_trait]
pub trait RelayHost: Send + Sync + 'static {
    fn accepts_messages_key(&self, _: &RelayIdentity) -> bool {
        false
    }

    fn usage(
        &self,
        identity: &RelayIdentity,
        protocol: GenerationProtocol,
    ) -> anyhow::Result<agent_usage::relay::RequestUsage>;
    fn error(&self, protocol: GenerationProtocol, status: StatusCode) -> Response;
    async fn control(
        &self,
        identity: &RelayIdentity,
        target: &str,
        body: &serde_json::Value,
    ) -> Result<Response, StatusCode>;
}

struct ServerState {
    vtcode_catalog: Vec<String>,
    vtcode_isolated_workspace: bool,
    binding: Arc<RelayBinding>,
    backend: Arc<dyn RelayBackend>,
    host: Arc<dyn RelayHost>,
    capacity: Arc<Semaphore>,
    control_capacity: Arc<Semaphore>,
    rate: parking_lot::Mutex<(Instant, u32)>,
    aionrs_mcp: Arc<std::sync::OnceLock<crate::aionrs_mcp::Socket>>,
    responses_effort: Arc<parking_lot::Mutex<Option<String>>>,
}

pub struct RelayServer {
    address: SocketAddr,
    binding: Arc<RelayBinding>,
    task: Option<JoinHandle<std::io::Result<()>>>,
    #[cfg(unix)]
    unix_socket: Option<std::path::PathBuf>,
    #[cfg(target_os = "linux")]
    sigit_mcp: Option<(std::path::PathBuf, JoinHandle<std::io::Result<()>>)>,
    aionrs_mcp: Arc<std::sync::OnceLock<crate::aionrs_mcp::Socket>>,
    responses_effort: Arc<parking_lot::Mutex<Option<String>>>,
}
impl RelayServer {
    pub async fn start(
        binding: Arc<RelayBinding>,
        backend: Arc<dyn RelayBackend>,
        host: Arc<dyn RelayHost>,
    ) -> anyhow::Result<Self> {
        Self::start_with_routes(binding, backend, host, Router::new()).await
    }

    pub async fn start_with_routes(
        binding: Arc<RelayBinding>,
        backend: Arc<dyn RelayBackend>,
        host: Arc<dyn RelayHost>,
        private_routes: Router,
    ) -> anyhow::Result<Self> {
        Self::start_with_routes_and_vtcode_catalog(
            binding,
            backend,
            host,
            private_routes,
            Vec::new(),
        )
        .await
    }

    pub async fn start_with_routes_and_vtcode_catalog(
        binding: Arc<RelayBinding>,
        backend: Arc<dyn RelayBackend>,
        host: Arc<dyn RelayHost>,
        private_routes: Router,
        vtcode_catalog: Vec<String>,
    ) -> anyhow::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let address = listener.local_addr()?;
        Self::start_listener(
            binding,
            backend,
            host,
            private_routes,
            vtcode_catalog,
            listener,
            address,
            None,
        )
    }

    #[cfg(unix)]
    pub async fn start_vtcode_unix(
        binding: Arc<RelayBinding>,
        backend: Arc<dyn RelayBackend>,
        host: Arc<dyn RelayHost>,
        private_routes: Router,
        vtcode_catalog: Vec<String>,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(
            binding.identity().session.ends_with(":vtcode"),
            "Unix model relay requires a VT Code session"
        );
        Self::start_private_unix(
            binding,
            backend,
            host,
            private_routes,
            vtcode_catalog,
            "shiju-vt-",
        )
    }

    #[cfg(all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    pub fn start_auggie_unix(
        binding: Arc<RelayBinding>,
        backend: Arc<dyn RelayBackend>,
        host: Arc<dyn RelayHost>,
        private_routes: Router,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(
            binding.identity().session.ends_with(":auggie"),
            "Unix model relay requires an Auggie session"
        );
        Self::start_private_unix(
            binding,
            backend,
            host,
            private_routes,
            Vec::new(),
            "shiju-auggie-",
        )
    }

    #[cfg(unix)]
    fn start_private_unix(
        binding: Arc<RelayBinding>,
        backend: Arc<dyn RelayBackend>,
        host: Arc<dyn RelayHost>,
        private_routes: Router,
        vtcode_catalog: Vec<String>,
        prefix: &str,
    ) -> anyhow::Result<Self> {
        let (directory, socket, listener) = private_unix_listener(prefix, "relay.sock")?;
        let mut server = Self::start_listener(
            binding,
            backend,
            host,
            private_routes,
            vtcode_catalog,
            listener,
            SocketAddr::from((Ipv4Addr::LOCALHOST, 1)),
            Some(directory),
        )?;
        server.unix_socket = Some(socket);
        Ok(server)
    }

    #[cfg(target_os = "linux")]
    pub fn bind_sigit_mcp_unix(&mut self, routes: Router) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.binding.identity().session.ends_with(":sigit")
                && self.sigit_mcp.is_none()
                && self.binding.accepts(self.binding.bearer_token(), self.binding.identity()),
            "siGit MCP listener requires an active, unbound siGit relay"
        );
        let (directory, socket, listener) = private_unix_listener("shiju-sigit-mcp-", "mcp.sock")?;
        let cancel = self.binding.cancelled().clone();
        let expires = self.binding.expires();
        let task = tokio::spawn(async move {
            let _directory = directory;
            tokio::select! {
                biased;
                () = cancel.cancelled() => Ok(()),
                () = async {
                    if let Some(expiry) = expires {
                        tokio::time::sleep_until(expiry.into()).await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                } => Ok(()),
                result = async { axum::serve(listener, routes).await } => result,
            }
        });
        self.sigit_mcp = Some((socket, task));
        Ok(())
    }

    fn start_listener(
        binding: Arc<RelayBinding>,
        backend: Arc<dyn RelayBackend>,
        host: Arc<dyn RelayHost>,
        private_routes: Router,
        vtcode_catalog: Vec<String>,
        listener: impl axum::serve::Listener<Addr: std::fmt::Debug>,
        address: SocketAddr,
        #[cfg(unix)] socket_directory: Option<tempfile::TempDir>,
        #[cfg(not(unix))] _socket_directory: Option<()>,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(
            vtcode_catalog.is_empty() || binding.identity().session.ends_with(":vtcode"),
            "VT Code MCP catalog requires a VT Code relay"
        );
        anyhow::ensure!(
            binding.accepts(binding.bearer_token(), binding.identity()),
            "inactive relay capability"
        );
        let aionrs_mcp = Arc::new(std::sync::OnceLock::new());
        let responses_effort = Arc::new(parking_lot::Mutex::new(None));
        let state = Arc::new(ServerState {
            vtcode_catalog,
            #[cfg(unix)]
            vtcode_isolated_workspace: socket_directory.is_some(),
            #[cfg(not(unix))]
            vtcode_isolated_workspace: false,
            aionrs_mcp: aionrs_mcp.clone(),
            responses_effort: responses_effort.clone(),
            binding: binding.clone(),
            backend,
            host,
            capacity: Arc::new(Semaphore::new(4)),
            control_capacity: Arc::new(Semaphore::new(8)),
            rate: parking_lot::Mutex::new((Instant::now(), 0)),
        });
        let router = Router::new()
            .route("/", post(handle))
            .route("/v1/chat/completions", post(handle))
            .route("/shiju/aionrs/mcp/{mount}", post(handle))
            .route("/v1/onerouter/chat/completions", post(handle))
            .route("/v1/onerouter/models", get(handle))
            .route("/v1/messages", post(handle_messages))
            .route("/v1/responses", post(handle_responses))
            .route("/v1beta/models", get(handle_gemini))
            .route("/v1beta/models/{*resource}", get(handle_gemini).post(handle_gemini))
            .with_state(state)
            .merge(private_routes);
        #[cfg(any(test, feature = "acceptance-diagnostics"))]
        let router = router.layer(axum::middleware::from_fn(
            |request: axum::extract::Request, next: axum::middleware::Next| async move {
                let route = match request.uri().path() {
                    "/v1/messages" => "messages",
                    "/v1/messages/count_tokens" => "count_tokens",
                    "/v1/models" => "models",
                    _ => "other",
                };
                let response = next.run(request).await;
                record_acceptance_status(route, response.status().as_u16());
                response
            },
        ));
        let cancel = binding.cancelled().clone();
        let expires = binding.expires();
        let task = tokio::spawn(async move {
            #[cfg(unix)]
            let _socket_directory = socket_directory;
            axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    if let Some(expires) = expires {
                        tokio::select! {
                            () = cancel.cancelled() => {},
                            () = tokio::time::sleep_until(expires.into()) => cancel.cancel(),
                        }
                    } else {
                        cancel.cancelled().await;
                    }
                })
                .await
        });
        Ok(Self {
            address,
            binding,
            task: Some(task),
            aionrs_mcp,
            responses_effort,
            #[cfg(unix)]
            unix_socket: None,
            #[cfg(target_os = "linux")]
            sigit_mcp: None,
        })
    }

    pub fn set_responses_effort(&self, effort: Option<String>) -> anyhow::Result<()> {
        let identity = self.binding.identity();
        anyhow::ensure!(
            identity.provider == "openai"
                && (identity.session.ends_with(":claude") || identity.session.ends_with(":codex")),
            "OpenAI Responses relay binding required"
        );
        *self.responses_effort.lock() = effort;
        Ok(())
    }

    pub fn bind_aionrs_mcp(&self, path: std::path::PathBuf, token: String) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.binding.identity().session.ends_with(":aionrs"),
            "aionrs relay binding required"
        );
        self.bind_aionrs_mcp_reviewed(path, token, None)
    }

    pub fn bind_aionrs_mcp_reviewed(
        &self,
        path: std::path::PathBuf,
        token: String,
        current: Option<std::sync::Arc<dyn Fn() -> bool + Send + Sync>>,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.binding.identity().session.ends_with(":aionrs"),
            "aionrs relay binding required"
        );
        self.aionrs_mcp
            .set(crate::aionrs_mcp::Socket { path, token, current })
            .map_err(|_| anyhow::anyhow!("aionrs MCP socket already bound"))
    }

    #[cfg(unix)]
    pub fn unix_socket(&self) -> Option<&std::path::Path> {
        self.unix_socket.as_deref()
    }

    #[cfg(target_os = "linux")]
    pub fn sigit_mcp_unix_socket(&self) -> Option<&std::path::Path> {
        self.sigit_mcp.as_ref().map(|(socket, _)| socket.as_path())
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }
    pub async fn shutdown(mut self) -> anyhow::Result<()> {
        self.binding.revoke();
        if let Some(task) = self.task.take() {
            task.await??;
        }
        #[cfg(target_os = "linux")]
        if let Some((_, task)) = self.sigit_mcp.take() {
            task.await??;
        }
        Ok(())
    }
}

#[cfg(unix)]
fn private_unix_listener(
    prefix: &str,
    name: &str,
) -> anyhow::Result<(tempfile::TempDir, std::path::PathBuf, tokio::net::UnixListener)> {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::Builder::new().prefix(prefix).tempdir()?;
    std::fs::set_permissions(directory.path(), std::fs::Permissions::from_mode(0o700))?;
    let socket = directory.path().canonicalize()?.join(name);
    let listener = tokio::net::UnixListener::bind(&socket)?;
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
    Ok((directory, socket, listener))
}
impl Drop for RelayServer {
    fn drop(&mut self) {
        self.binding.revoke();
    }
}

struct RequestGuard {
    cancel: CancellationToken,
    _permit: OwnedSemaphorePermit,
    usage: Option<agent_usage::relay::RequestUsage>,
}
impl Drop for RequestGuard {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

async fn handle_gemini(state: State<Arc<ServerState>>, request: Request) -> Response {
    let response = handle(state.clone(), request).await;
    if response.status().is_success() {
        response
    } else {
        state.host.error(GenerationProtocol::Gemini, response.status())
    }
}

async fn handle_responses(state: State<Arc<ServerState>>, request: Request) -> Response {
    let response = handle(state.clone(), request).await;
    if response.status() == StatusCode::BAD_REQUEST
        && let Some(reason) = response.extensions().get::<UpstreamBadRequest>()
    {
        reason.response()
    } else if let Some(reason) = response.extensions().get::<UpstreamConnectionFailed>() {
        reason.response()
    } else if response.status().is_success() {
        response
    } else {
        state.host.error(GenerationProtocol::Responses, response.status())
    }
}

async fn handle_messages(state: State<Arc<ServerState>>, request: Request) -> Response {
    let response = handle(state.clone(), request).await;
    if response.status().is_success() {
        response
    } else {
        state.host.error(GenerationProtocol::Messages, response.status())
    }
}

async fn handle(State(state): State<Arc<ServerState>>, request: Request) -> Response {
    let gemini = request.uri().path().starts_with("/v1beta/models");
    let bearer = request
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    if request.headers().contains_key("authorization") && bearer.is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let api_key_header = if gemini {
        Some("x-goog-api-key")
    } else if request.uri().path() == "/v1/messages"
        && state.host.accepts_messages_key(state.binding.identity())
    {
        Some("x-api-key")
    } else {
        None
    };
    let api_key = api_key_header
        .and_then(|name| request.headers().get(name))
        .and_then(|value| value.to_str().ok());
    let token = match (bearer, api_key) {
        (Some(t), None) | (None, Some(t)) => t,
        _ => return StatusCode::UNAUTHORIZED.into_response(),
    };
    if !state.binding.accepts(token, state.binding.identity()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if let Some(mount) = request.uri().path().strip_prefix("/shiju/aionrs/mcp/") {
        let (Ok(mount), Some(socket)) = (mount.parse::<usize>(), state.aionrs_mcp.get()) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        if !socket.accepts() {
            state.binding.revoke();
            return StatusCode::FORBIDDEN.into_response();
        }
        if !socket.path.exists() {
            return StatusCode::NOT_FOUND.into_response();
        }
        let Ok(_permit) = state.control_capacity.clone().try_acquire_owned() else {
            return StatusCode::TOO_MANY_REQUESTS.into_response();
        };
        return tokio::select! {
            () = state.binding.cancelled().cancelled() => StatusCode::UNAUTHORIZED.into_response(),
            () = crate::aionrs_mcp::wait_for_revocation(socket.current.clone()) => {
                state.binding.revoke();
                StatusCode::FORBIDDEN.into_response()
            },
            response = crate::aionrs_mcp::handle(socket, mount, request) => {
                if socket.accepts() { response } else {
                    state.binding.revoke();
                    StatusCode::FORBIDDEN.into_response()
                }
            },
        };
    }
    let corust = state.binding.identity().session.ends_with(":corust-agent");
    if corust && request.uri().path() == "/v1/onerouter/models" {
        if request.uri().query().is_some() {
            return StatusCode::BAD_REQUEST.into_response();
        }
        let model = &state.binding.identity().model;
        return axum::Json(serde_json::json!({
            "provider": "onerouter",
            "models": [{"id": model, "internal_id": model, "display_name": model}],
        }))
        .into_response();
    }
    let kiro = state.binding.identity().session.ends_with(":kiro");
    let kiro_control = kiro && request.uri().path() == "/";
    let kiro_target = request
        .headers()
        .get("x-amz-target")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let metadata = gemini && request.method() == axum::http::Method::GET;
    let path = if gemini {
        let resource = request.uri().path().strip_prefix("/v1beta/models/");
        let (name, action) = match resource {
            Some(r) => r.split_once(':').map_or((Some(r), None), |(n, a)| (Some(n), Some(a))),
            None => (None, None),
        };
        let antigravity = state.binding.identity().session.ends_with(":antigravity");
        if name.is_some_and(|n| {
            n != state.binding.identity().model
                && !(antigravity
                    && matches!(n, "gemini-3.1-pro-preview" | "gemini-3.1-flash-lite-preview"))
        }) {
            return StatusCode::FORBIDDEN.into_response();
        }
        match (metadata, action, name) {
            (true, None, _) => {
                if name.is_some() {
                    "/v1beta/model"
                } else {
                    "/v1beta/models"
                }
            }
            (false, Some("generateContent"), Some(_)) => "/v1beta/generateContent",
            (false, Some("streamGenerateContent"), Some(_)) => "/v1beta/streamGenerateContent",
            _ => return StatusCode::NOT_FOUND.into_response(),
        }
    } else {
        match request.uri().path() {
            "/" if kiro_control => "/kiro/control",
            "/v1/chat/completions" => "/v1/chat/completions",
            "/v1/onerouter/chat/completions" if corust => "/v1/chat/completions",
            "/v1/messages" => "/v1/messages",
            "/v1/responses" => "/v1/responses",
            _ => return StatusCode::NOT_FOUND.into_response(),
        }
    };
    if request.uri().query().is_some_and(|q| {
        !matches!(
            (path, q),
            ("/v1beta/streamGenerateContent", "alt=sse") | ("/v1/messages", "beta=true")
        )
    }) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let capacity = if kiro_control { &state.control_capacity } else { &state.capacity };
    let Ok(permit) = capacity.clone().try_acquire_owned() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    {
        let mut rate = state.rate.lock();
        if rate.0.elapsed() >= Duration::from_secs(60) {
            *rate = (Instant::now(), 0);
        }
        if rate.1 >= 60 {
            return StatusCode::TOO_MANY_REQUESTS.into_response();
        }
        rate.1 += 1;
    }
    let cancel = state.binding.cancelled().child_token();
    let usage = if metadata || kiro_control {
        None
    } else {
        let protocol = match path {
            "/v1/messages" => GenerationProtocol::Messages,
            "/v1/responses" => GenerationProtocol::Responses,
            "/v1beta/generateContent" | "/v1beta/streamGenerateContent" => {
                GenerationProtocol::Gemini
            }
            _ => GenerationProtocol::Chat,
        };
        let host = Arc::clone(&state.host);
        let binding = Arc::clone(&state.binding);
        let result =
            tokio::task::spawn_blocking(move || host.usage(binding.identity(), protocol)).await;
        match result {
            Ok(Ok(usage)) => Some(usage),
            _ => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        }
    };
    let mut guard = RequestGuard { cancel: cancel.clone(), _permit: permit, usage };
    let expires = state.binding.expires().map(tokio::time::Instant::from_std);
    let deadline = capped_deadline(REQUEST_TIMEOUT, expires);
    let mut streaming = false;
    let aionrs =
        path == "/v1/chat/completions" && state.binding.identity().session.ends_with(":aionrs");
    let response = async {
        let body = tokio::time::timeout_at(deadline, to_bytes(request.into_body(), BODY_LIMIT))
            .await
            .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
            .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
        let mut json: serde_json::Value = if metadata {
            serde_json::json!({})
        } else {
            serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?
        };
        if kiro_control {
            if kiro_target == "KiroRuntimeService.GetFeatureConfiguration" {
                return model_protocol::kiro::control(&kiro_target, &json, "")
                    .map(|value| axum::Json(value).into_response());
            }
            let control = state.host.control(state.binding.identity(), &kiro_target, &json);
            return tokio::time::timeout_at(deadline, control)
                .await
                .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?;
        }
        if kiro && path == "/v1/responses" {
            model_protocol::kiro::responses(&mut json)?;
        }
        if gemini {
            let object = json.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
            if object
                .get("model")
                .is_some_and(|v| v.as_str() != Some(state.binding.identity().model.as_str()))
            {
                return Err(StatusCode::FORBIDDEN);
            }
            object.insert("model".into(), state.binding.identity().model.clone().into());
            if object.contains_key("stream") {
                return Err(StatusCode::BAD_REQUEST);
            }
            if !metadata {
                object.insert("stream".into(), (path == "/v1beta/streamGenerateContent").into());
            }
        }
        let vtcode =
            path == "/v1/chat/completions" && state.binding.identity().session.ends_with(":vtcode");
        if vtcode {
            retain_vtcode_tools(&mut json, &state.vtcode_catalog, state.vtcode_isolated_workspace);
        }

        if aionrs {
            crate::aionrs_mcp::retain_tools(state.aionrs_mcp.get(), &mut json).await?;
        }
        if corust {
            retain_corust_tools(&mut json);
        }
        let codex_effort = path == "/v1/responses"
            && state.binding.identity().session.ends_with(":codex")
            && apply_codex_effort(&mut json, state.responses_effort.lock().as_deref())?;
        let body = if codex_effort
            || corust
            || aionrs
            || vtcode
            || gemini
            || (kiro && path == "/v1/responses")
        {
            Bytes::from(serde_json::to_vec(&json).map_err(|_| StatusCode::BAD_REQUEST)?)
        } else {
            body
        };
        let Some(object) = json.as_object() else {
            return Err(StatusCode::BAD_REQUEST);
        };
        if [
            "base_url",
            "api_base",
            "api_key",
            "authorization",
            "headers",
            "url",
            "provider",
            "tenant",
            "session",
            "generation",
        ]
        .iter()
        .any(|key| object.contains_key(*key))
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        if object.get("model").and_then(serde_json::Value::as_str)
            != Some(state.binding.identity().model.as_str())
        {
            use model_transport::relay_diagnostics::{self, Phase, Rejection};
            relay_diagnostics::reject(
                state.binding.identity(),
                Phase::Request,
                Rejection::RequestModel,
                StatusCode::FORBIDDEN,
            );
            return Err(StatusCode::FORBIDDEN);
        }
        let claude_responses_effort =
            if path == "/v1/messages" && state.binding.identity().session.ends_with(":claude") {
                state.responses_effort.lock().clone()
            } else {
                None
            };
        streaming = object.get("stream").and_then(serde_json::Value::as_bool) == Some(true);
        let request = RelayRequest { path, body, claude_responses_effort };
        let execute = state.backend.execute(state.binding.identity(), request, cancel.clone());
        let headers_deadline =
            if streaming { capped_deadline(STREAM_IDLE_TIMEOUT, expires) } else { deadline };
        tokio::time::timeout_at(headers_deadline, execute)
            .await
            .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
    };
    let response = tokio::select! {
        biased;
        () = cancel.cancelled() => return StatusCode::UNAUTHORIZED.into_response(),
        response = response => response,
    };
    let response = match response {
        Ok(response) => response,
        Err(status) => {
            if let Some(usage) = &mut guard.usage {
                usage.fail(status);
            }
            return status.into_response();
        }
    };
    if !response.status().is_success() {
        if let Some(usage) = &mut guard.usage {
            usage.fail(response.status());
        }
        if path == "/v1/responses"
            && (response.extensions().get::<UpstreamConnectionFailed>().is_some()
                || (response.status() == StatusCode::BAD_REQUEST
                    && response.extensions().get::<UpstreamBadRequest>().is_some()))
        {
            return response;
        }
        return StatusCode::BAD_GATEWAY.into_response();
    }
    let usage = guard.usage.take();
    let (mut parts, body) = response.into_parts();
    let content_type = parts.headers.get(axum::http::header::CONTENT_TYPE).cloned();
    let body = if aionrs
        && content_type
            .as_ref()
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("text/event-stream"))
    {
        crate::aionrs_stream::separate_inline_reasoning(body)
    } else {
        body
    };
    parts.headers.clear();
    if let Some(value) = content_type {
        parts.headers.insert(axum::http::header::CONTENT_TYPE, value);
    }
    let response =
        Response::from_parts(parts, relay_body(body, guard, streaming, deadline, expires));
    match usage {
        Some(usage) => usage.response(response),
        None => response,
    }
}

fn apply_codex_effort(
    body: &mut serde_json::Value,
    effort: Option<&str>,
) -> Result<bool, StatusCode> {
    let Some(effort) = effort else { return Ok(false) };
    let object = body.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
    let reasoning = object.entry("reasoning").or_insert(serde_json::Value::Null);
    if reasoning.is_null() {
        *reasoning = serde_json::json!({});
    }
    reasoning
        .as_object_mut()
        .ok_or(StatusCode::BAD_REQUEST)?
        .insert("effort".into(), effort.into());
    Ok(true)
}

fn capped_deadline(
    timeout: Duration,
    expires: Option<tokio::time::Instant>,
) -> tokio::time::Instant {
    let deadline = tokio::time::Instant::now() + timeout;
    expires.map_or(deadline, |expiry| expiry.min(deadline))
}

#[derive(Default)]
struct SseEventScanner {
    started: bool,
    bom_pos: u8,
    line_len: usize,
    content_len: usize,
    pending_cr: bool,
    /// Prefix match count against `b"data:"` (0..=5), or `u8::MAX` on mismatch.
    data_match: u8,
    has_data: bool,
    utf8_carry: [u8; 4],
    utf8_carry_len: u8,
}

impl SseEventScanner {
    fn validate_utf8_chunk(&mut self, bytes: &[u8]) -> Result<(), ()> {
        if self.utf8_carry_len == 0 && bytes.is_ascii() {
            return Ok(());
        }
        let mut slice = bytes;
        if self.utf8_carry_len > 0 {
            let carry_len = usize::from(self.utf8_carry_len);
            let take = (4 - carry_len).min(slice.len());
            self.utf8_carry[carry_len..carry_len + take].copy_from_slice(&slice[..take]);
            let combined = &self.utf8_carry[..carry_len + take];
            match std::str::from_utf8(combined) {
                Ok(_) => {
                    self.utf8_carry_len = 0;
                    slice = &slice[take..];
                }
                Err(err) => {
                    let valid = err.valid_up_to();
                    if valid > 0 {
                        let consumed_from_slice = valid.saturating_sub(carry_len);
                        self.utf8_carry_len = 0;
                        slice = &slice[consumed_from_slice..];
                    } else if err.error_len().is_none() {
                        self.utf8_carry_len = (carry_len + take) as u8;
                        return Ok(());
                    } else {
                        return Err(());
                    }
                }
            }
        }
        if slice.is_empty() || slice.is_ascii() {
            return Ok(());
        }
        match std::str::from_utf8(slice) {
            Ok(_) => Ok(()),
            Err(err) => {
                if err.error_len().is_some() {
                    return Err(());
                }
                let rem = &slice[err.valid_up_to()..];
                if rem.len() > 3 {
                    return Err(());
                }
                self.utf8_carry[..rem.len()].copy_from_slice(rem);
                self.utf8_carry_len = rem.len() as u8;
                Ok(())
            }
        }
    }

    fn finish_line(&mut self) -> bool {
        let mut event_completed = false;
        if self.content_len == 0 {
            if self.has_data {
                event_completed = true;
                self.has_data = false;
            }
        } else if self.data_match == 5 || (self.data_match == 4 && self.content_len == 4) {
            self.has_data = true;
        }
        self.started = true;
        self.bom_pos = 0;
        self.line_len = 0;
        self.content_len = 0;
        self.data_match = 0;
        event_completed
    }

    fn push(&mut self, bytes: &[u8], limit: usize) -> Result<bool, ()> {
        self.validate_utf8_chunk(bytes)?;
        let mut event_completed = false;
        for &byte in bytes {
            self.line_len = self.line_len.checked_add(1).ok_or(())?;
            if self.line_len > limit {
                return Err(());
            }
            if self.pending_cr {
                if byte == b'\n' {
                    self.pending_cr = false;
                    if self.finish_line() {
                        event_completed = true;
                    }
                    continue;
                }
                return Err(());
            }
            if byte == b'\r' {
                self.pending_cr = true;
                continue;
            }
            if byte == b'\n' {
                if self.finish_line() {
                    event_completed = true;
                }
                continue;
            }

            if !self.started {
                if self.line_len == 1 && byte == 0xEF {
                    self.bom_pos = 1;
                    continue;
                }
                if self.bom_pos == 1 {
                    if byte == 0xBB {
                        self.bom_pos = 2;
                        continue;
                    }
                    self.bom_pos = 0;
                    self.content_len = self.content_len.saturating_add(1);
                    self.data_match = u8::MAX;
                } else if self.bom_pos == 2 {
                    if byte == 0xBF {
                        self.bom_pos = 3;
                        continue;
                    }
                    self.bom_pos = 0;
                    self.content_len = self.content_len.saturating_add(2);
                    self.data_match = u8::MAX;
                }
            }

            self.content_len = self.content_len.saturating_add(1);
            if self.data_match < 5 {
                if byte == b"data:"[usize::from(self.data_match)] {
                    self.data_match += 1;
                } else {
                    self.data_match = u8::MAX;
                }
            }
        }
        Ok(event_completed)
    }
}

fn relay_body(
    body: Body,
    guard: RequestGuard,
    streaming: bool,
    request_deadline: tokio::time::Instant,
    expires: Option<tokio::time::Instant>,
) -> Body {
    use futures_util::StreamExt;
    use std::io::{Error, ErrorKind};

    let deadline =
        if streaming { capped_deadline(STREAM_IDLE_TIMEOUT, expires) } else { request_deadline };
    let sleep = Box::pin(tokio::time::sleep_until(deadline));
    let scanner = SseEventScanner::default();
    Body::from_stream(futures_util::stream::try_unfold(
        (body.into_data_stream(), guard, sleep, scanner),
        move |(mut stream, guard, mut sleep, mut scanner)| async move {
            let next = tokio::select! {
                biased;
                () = guard.cancel.cancelled() => return Err(Error::new(ErrorKind::Interrupted, "relay cancelled")),
                () = sleep.as_mut() => return Err(Error::new(ErrorKind::TimedOut, "relay timed out")),
                next = stream.next() => next,
            };
            let Some(chunk) = next else { return Ok(None) };
            let bytes = chunk.map_err(|_| Error::other("relay stream failed"))?;
            if streaming
                && scanner
                    .push(&bytes, BODY_LIMIT)
                    .map_err(|()| Error::other("invalid relay SSE framing"))?
            {
                sleep.as_mut().reset(capped_deadline(STREAM_IDLE_TIMEOUT, expires));
            }
            Ok(Some((bytes, (stream, guard, sleep, scanner))))
        },
    ))
}

#[cfg(any(test, feature = "acceptance-diagnostics"))]
fn record_acceptance_status(route: &'static str, status: u16) {
    let Some(path) = std::env::var_os("VW_ACP_ACCEPTANCE_DIAGNOSTICS") else { return };
    static STATUS: std::sync::LazyLock<parking_lot::Mutex<Vec<serde_json::Value>>> =
        std::sync::LazyLock::new(|| parking_lot::Mutex::new(Vec::new()));
    let mut observations = STATUS.lock();
    if observations.len() < 128 {
        observations.push(serde_json::json!({"route":route,"status":status}));
    }
    if let Ok(bytes) = serde_json::to_vec(&*observations) {
        let path = std::path::PathBuf::from(path).with_extension("relay.json");
        let _ = std::fs::write(path, bytes);
    }
}

fn retain_corust_tools(request: &mut serde_json::Value) {
    if let Some(tools) = request.get_mut("tools").and_then(serde_json::Value::as_array_mut) {
        tools.retain(|tool| {
            matches!(
                tool.pointer("/function/name").and_then(serde_json::Value::as_str),
                Some(
                    "read_file"
                        | "write_file"
                        | "glob"
                        | "grep"
                        | "rustcodegraph_query"
                        | "rustcodegraph_callers"
                        | "rustcodegraph_node"
                )
            )
        });
    }
}

fn retain_vtcode_tools(
    request: &mut serde_json::Value,
    catalog: &[String],
    isolated_workspace: bool,
) {
    if let Some(tools) = request.get_mut("tools").and_then(serde_json::Value::as_array_mut) {
        tools.retain(|tool| {
            tool.pointer("/function/name").and_then(serde_json::Value::as_str).is_some_and(|name| {
                name == "list_files"
                    || (!isolated_workspace
                        && matches!(
                            name,
                            "read_file"
                                | "code_search"
                                | "apply_patch"
                                | "load_skill"
                                | "load_skill_resource"
                        ))
                    || catalog.iter().any(|tool| tool == name)
            })
        });
    }
}

#[cfg(test)]
#[path = "codex_effort_tests.rs"]
mod codex_effort_tests;

#[cfg(test)]
#[path = "timeout_tests.rs"]
mod timeout_tests;

#[cfg(test)]
#[path = "vtcode_tests.rs"]
mod vtcode_tests;

#[cfg(test)]
#[path = "corust_tests.rs"]
mod corust_tests;

#[path = "stakpak_windows.rs"]
pub mod stakpak_windows;

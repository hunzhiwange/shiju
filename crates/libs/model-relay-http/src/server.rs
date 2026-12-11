use model_protocol::responses::UpstreamBadRequest;
use model_protocols::ModelProtocol as GenerationProtocol;
use model_transport::{RelayBinding, RelayIdentity, upstream::REQUEST_TIMEOUT};
use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    extract::{Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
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

const BODY_LIMIT: usize = 4 * 1024 * 1024;
const STREAM_IDLE_TIMEOUT: Duration = Duration::from_secs(300);

/// Model input and relay-owned controls cross into the provider transport.
pub struct RelayRequest {
    pub path: &'static str,
    pub body: Bytes,
    pub claude_responses_effort: Option<String>,
}

/// Protocol transport boundary implemented by the low-level provider adapters.
/// Implementations must revalidate the bound provider/model and credentials on each call,
/// disable redirects, and never execute returned tool calls or enter session/prompt.
#[async_trait::async_trait]
pub trait RelayBackend: Send + Sync + 'static {
    async fn execute(
        &self,
        identity: &RelayIdentity,
        request: RelayRequest,
        cancel: CancellationToken,
    ) -> Result<Response, StatusCode>;
}

/// Host services that require the application catalog and request context.
#[async_trait::async_trait]
pub trait RelayHost: Send + Sync + 'static {
    fn accepts_messages_key(&self, _: &RelayIdentity) -> bool { false }

    fn usage(&self, identity: &RelayIdentity, protocol: GenerationProtocol) -> anyhow::Result<agent_usage::relay::RequestUsage>;
    fn error(&self, protocol: GenerationProtocol, status: StatusCode) -> Response;
    async fn control(&self, identity: &RelayIdentity, target: &str, body: &serde_json::Value) -> Result<Response, StatusCode>;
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
    claude_responses_effort: Arc<parking_lot::Mutex<Option<String>>>,
}

/// A dedicated listener per capability makes tokens unusable against other sessions.
/// Dropping the owner revokes the capability; shutdown additionally joins all HTTP tasks.
pub struct RelayServer {
    address: SocketAddr,
    binding: Arc<RelayBinding>,
    task: Option<JoinHandle<std::io::Result<()>>>,
    #[cfg(unix)]
    unix_socket: Option<std::path::PathBuf>,
    #[cfg(target_os = "linux")]
    sigit_mcp: Option<(std::path::PathBuf, JoinHandle<std::io::Result<()>>)>,
    aionrs_mcp: Arc<std::sync::OnceLock<crate::aionrs_mcp::Socket>>,
    claude_responses_effort: Arc<parking_lot::Mutex<Option<String>>>,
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
        Self::start_with_routes_and_vtcode_catalog(binding, backend, host, private_routes, Vec::new()).await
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
        Self::start_listener(binding, backend, host, private_routes, vtcode_catalog, listener, address, None)
    }

    /// Bind the production model and verified MCP routes without a TCP listener.
    /// The returned logical address is only for HTTP URI construction over the socket.
    #[cfg(unix)]
    pub async fn start_vtcode_unix(
        binding: Arc<RelayBinding>,
        backend: Arc<dyn RelayBackend>,
        host: Arc<dyn RelayHost>,
        private_routes: Router,
        vtcode_catalog: Vec<String>,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(binding.identity().session.ends_with(":vtcode"),
            "Unix model relay requires a VT Code session");
        Self::start_private_unix(binding, backend, host, private_routes, vtcode_catalog, "shiju-vt-")
    }

    /// Own a single socket for the approved Auggie model and MCP routes.
    #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
    pub fn start_auggie_unix(
        binding: Arc<RelayBinding>,
        backend: Arc<dyn RelayBackend>,
        host: Arc<dyn RelayHost>,
        private_routes: Router,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(binding.identity().session.ends_with(":auggie"),
            "Unix model relay requires an Auggie session");
        Self::start_private_unix(binding, backend, host, private_routes, Vec::new(), "shiju-auggie-")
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
            binding, backend, host, private_routes, vtcode_catalog, listener,
            SocketAddr::from((Ipv4Addr::LOCALHOST, 1)), Some(directory),
        )?;
        server.unix_socket = Some(socket);
        Ok(server)
    }

    /// Expose only the reviewed MCP routes on a second, Unix-only listener.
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
        anyhow::ensure!(vtcode_catalog.is_empty() || binding.identity().session.ends_with(":vtcode"),
            "VT Code MCP catalog requires a VT Code relay");
        anyhow::ensure!(
            binding.accepts(binding.bearer_token(), binding.identity()),
            "inactive relay capability"
        );
        let aionrs_mcp = Arc::new(std::sync::OnceLock::new());
        let claude_responses_effort = Arc::new(parking_lot::Mutex::new(None));
        let state = Arc::new(ServerState {
            vtcode_catalog,
            #[cfg(unix)]
            vtcode_isolated_workspace: socket_directory.is_some(),
            #[cfg(not(unix))]
            vtcode_isolated_workspace: false,
            aionrs_mcp: aionrs_mcp.clone(),
            claude_responses_effort: claude_responses_effort.clone(),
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
            address, binding, task: Some(task), aionrs_mcp, claude_responses_effort,
            #[cfg(unix)]
            unix_socket: None,
            #[cfg(target_os = "linux")]
            sigit_mcp: None,
        })
    }

    pub fn set_claude_responses_effort(&self, effort: Option<String>) -> anyhow::Result<()> {
        let identity = self.binding.identity();
        anyhow::ensure!(
            identity.provider == "openai" && identity.session.ends_with(":claude"),
            "Claude Responses relay binding required"
        );
        *self.claude_responses_effort.lock() = effort;
        Ok(())
    }

    pub fn bind_aionrs_mcp(&self, path: std::path::PathBuf, token: String) -> anyhow::Result<()> {
        anyhow::ensure!(self.binding.identity().session.ends_with(":aionrs"), "aionrs relay binding required");
        self.bind_aionrs_mcp_reviewed(path, token, None)
    }

    pub fn bind_aionrs_mcp_reviewed(
        &self, path: std::path::PathBuf, token: String,
        current: Option<std::sync::Arc<dyn Fn() -> bool + Send + Sync>>,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(self.binding.identity().session.ends_with(":aionrs"), "aionrs relay binding required");
        self.aionrs_mcp.set(crate::aionrs_mcp::Socket { path, token, current })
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

    /// TCP listener address, or a logical HTTP origin when `unix_socket` is set.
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
    if response.status().is_success() { response } else { state.host.error(GenerationProtocol::Gemini, response.status()) }
}

async fn handle_responses(state: State<Arc<ServerState>>, request: Request) -> Response {
    let response = handle(state.clone(), request).await;
    if response.status() == StatusCode::BAD_REQUEST
        && let Some(reason) = response.extensions().get::<UpstreamBadRequest>()
    {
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
        // Corust validates its relay credential against this catalog. Expose
        // only the model already bound to the authenticated request.
        let model = &state.binding.identity().model;
        return axum::Json(serde_json::json!({
            "provider": "onerouter",
            "models": [{"id": model, "internal_id": model, "display_name": model}],
        })).into_response();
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
        // The reviewed Antigravity runtime uses two fixed Gemini API resources.
        // The authenticated request is still rewritten to its bound catalog model below.
        let antigravity = state.binding.identity().session.ends_with(":antigravity");
        if name.is_some_and(|n| n != state.binding.identity().model
            && !(antigravity && matches!(n, "gemini-3.1-pro-preview" | "gemini-3.1-flash-lite-preview")))
        {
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
    // Kiro initializes its local catalog/settings concurrently. Keep this bounded
    // local-only lane separate from the four upstream model request permits.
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
    let usage = if metadata || kiro_control { None } else {
        let protocol = match path {
            "/v1/messages" => GenerationProtocol::Messages,
            "/v1/responses" => GenerationProtocol::Responses,
            "/v1beta/generateContent" | "/v1beta/streamGenerateContent" => GenerationProtocol::Gemini,
            _ => GenerationProtocol::Chat,
        };
        let result = state.host.usage(state.binding.identity(), protocol);
        match result { Ok(usage) => Some(usage), Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response() }
    };
    let mut guard = RequestGuard { cancel: cancel.clone(), _permit: permit, usage };
    let expires = state.binding.expires().map(tokio::time::Instant::from_std);
    let deadline = capped_deadline(REQUEST_TIMEOUT, expires);
    let mut streaming = false;
    let aionrs = path == "/v1/chat/completions"
        && state.binding.identity().session.ends_with(":aionrs");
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
            // This fixed-version wire-format flag carries no model data or grant.
            // Kiro falls back to its unsupported legacy protocol if resolving the
            // provider catalog delays this local response beyond five seconds.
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
        let vtcode = path == "/v1/chat/completions"
            && state.binding.identity().session.ends_with(":vtcode");
        if vtcode {
            retain_vtcode_tools(&mut json, &state.vtcode_catalog, state.vtcode_isolated_workspace);
        }

        if aionrs {
            crate::aionrs_mcp::retain_tools(state.aionrs_mcp.get(), &mut json).await?;
        }
        if corust {
            retain_corust_tools(&mut json);
        }
        let body = if corust || aionrs || vtcode || gemini || (kiro && path == "/v1/responses") {
            Bytes::from(serde_json::to_vec(&json).map_err(|_| StatusCode::BAD_REQUEST)?)
        } else {
            body
        };
        // Address/auth/session override keys are not part of any accepted protocol.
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
                state.binding.identity(), Phase::Request, Rejection::RequestModel, StatusCode::FORBIDDEN,
            );
            return Err(StatusCode::FORBIDDEN);
        }
        let claude_responses_effort = if path == "/v1/messages" {
            state.claude_responses_effort.lock().clone()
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
        },
    };
    // Never expose redirects (including Location credentials) or arbitrary backend errors.
    if !response.status().is_success() {
        if let Some(usage) = &mut guard.usage {
            usage.fail(response.status());
        }
        if path == "/v1/responses"
            && response.status() == StatusCode::BAD_REQUEST
            && response.extensions().get::<UpstreamBadRequest>().is_some()
        {
            // The Responses handler replaces this with the fixed error envelope.
            return response;
        }
        return StatusCode::BAD_GATEWAY.into_response();
    }
    let usage = guard.usage.take();
    let (mut parts, body) = response.into_parts();
    let content_type = parts.headers.get(axum::http::header::CONTENT_TYPE).cloned();
    let body = if aionrs && content_type.as_ref().and_then(|value| value.to_str().ok())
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
    let response = Response::from_parts(parts, relay_body(body, guard, streaming, deadline, expires));
    match usage { Some(usage) => usage.response(response), None => response }
}

fn capped_deadline(
    timeout: Duration,
    expires: Option<tokio::time::Instant>,
) -> tokio::time::Instant {
    let deadline = tokio::time::Instant::now() + timeout;
    expires.map_or(deadline, |expiry| expiry.min(deadline))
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
    let lines = model_protocol::sse_framing::Lines::default();
    Body::from_stream(futures_util::stream::try_unfold(
        (body.into_data_stream(), guard, deadline, lines, false),
        move |(mut stream, guard, mut deadline, mut lines, mut has_data)| async move {
            let next = tokio::select! {
                biased;
                () = guard.cancel.cancelled() => return Err(Error::new(ErrorKind::Interrupted, "relay cancelled")),
                () = tokio::time::sleep_until(deadline) => return Err(Error::new(ErrorKind::TimedOut, "relay timed out")),
                next = stream.next() => next,
            };
            let Some(chunk) = next else { return Ok(None) };
            let bytes = chunk.map_err(|_| Error::other("relay stream failed"))?;
            if streaming {
                // Only complete SSE events renew the timer. Comments and partial reads do not.
                for line in lines
                    .push(&bytes, BODY_LIMIT)
                    .map_err(|_| Error::other("invalid relay SSE framing"))?
                {
                    if line.is_empty() {
                        if has_data {
                            deadline = capped_deadline(STREAM_IDLE_TIMEOUT, expires);
                            has_data = false;
                        }
                    } else if line == "data" || line.starts_with("data:") {
                        has_data = true;
                    }
                }
            }
            Ok(Some((bytes, (stream, guard, deadline, lines, has_data))))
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
                    "read_file" | "write_file" | "glob" | "grep"
                        | "rustcodegraph_query" | "rustcodegraph_callers" | "rustcodegraph_node"
                )
            )
        });
    }
}

fn retain_vtcode_tools(request: &mut serde_json::Value, catalog: &[String], isolated_workspace: bool) {
    if let Some(tools) = request.get_mut("tools").and_then(serde_json::Value::as_array_mut) {
        // The native catalog still advertises shell tools when its sandbox denies them.
        // Expose only the read and patch surfaces supported by the managed launch.
        tools.retain(|tool| {
            tool.pointer("/function/name").and_then(serde_json::Value::as_str).is_some_and(|name| {
                name == "list_files"
                    || (!isolated_workspace
                        && matches!(name, "read_file" | "code_search" | "apply_patch" | "load_skill" | "load_skill_resource"))
                    || catalog.iter().any(|tool| tool == name)
            })
        });
    }
}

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

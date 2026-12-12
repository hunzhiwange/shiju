use super::stream_adapter::terminal_from_error_message;
use cli_interaction_model::{UiRuntimeEvent, UiRuntimeTerminalEvent};
use super::stream_adapter::adapt_gateway_stream_event;
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use config_aggregate::AcpAgentConfig;
use vw_api_agent_scheduler::AgentSchedulerScopeDto;
use vw_api_transport::id::{DEFAULT_USER_ID, ProjectScope, UserId};
use {
    vw_api_transport::id::SessionId,
    vw_api_transport::id::TenantScope,
};
use vw_api_project::{ProjectDto, ResolveProjectRequest};
use vw_gateway_client::{
    GatewayAuth, GatewayChatStreamRequest, GatewayClient, GatewayEndpoint,
};

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayPreflightOutcome {
    Ready,
    Started,
}

#[cfg(not(target_arch = "wasm32"))]
impl GatewayPreflightOutcome {
    pub fn started_gateway(self) -> bool {
        matches!(self, Self::Started)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayClientBootstrapConfig {
    pub host: String,
    pub port: u16,
    pub skey: Option<String>,
    pub platform_id: String,
    pub company_id: String,
    pub user_id: String,
}

impl Default for GatewayClientBootstrapConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: config_gateway::DEFAULT_GATEWAY_PORT,
            skey: None,
            platform_id: "10000".to_string(),
            company_id: "100000000".to_string(),
            user_id: DEFAULT_USER_ID.to_owned(),
        }
    }
}

impl GatewayClientBootstrapConfig {
    pub fn load(config_path: &Path) -> Self {
        let mut bootstrap = Self::default();

        let Some(config_dir) = config_path.parent() else {
            return bootstrap;
        };
        let bootstrap_path = config_dir.join("gateway-client-bootstrap.json");
        let contents = match std::fs::read_to_string(&bootstrap_path) {
            Ok(contents) => contents,
            Err(err) => {
                tracing::warn!(
                    path = %bootstrap_path.display(),
                    error = %err,
                    "failed to read cli gateway bootstrap config, using defaults"
                );
                return bootstrap;
            }
        };

        let root = match serde_json::from_str::<serde_json::Value>(&contents) {
            Ok(root) => root,
            Err(err) => {
                tracing::warn!(
                    path = %bootstrap_path.display(),
                    error = %err,
                    "failed to parse cli gateway bootstrap config, using defaults"
                );
                return bootstrap;
            }
        };

        bootstrap.apply_json_root(&root);
        bootstrap
    }

    pub fn endpoint(&self) -> GatewayEndpoint {
        let tenant_scope = TenantScope::new(self.platform_id.clone(), self.company_id.clone())
            .expect("CLI gateway bootstrap tenant IDs must not be empty");
        let user_id = UserId::new(self.user_id.trim()).expect("CLI gateway bootstrap user ID must not be empty");
        let mut endpoint = GatewayEndpoint::new(self.host.clone(), self.port)
            .with_tenant_scope(tenant_scope)
            .with_user_id(user_id);
        if let Some(auth) = self.auth() {
            endpoint = endpoint.with_auth(auth);
        }
        endpoint
    }

    fn apply_json_root(&mut self, root: &serde_json::Value) {
        let gateway = root.get("gateway_client").unwrap_or(root);
        let active_id = gateway.get("active_server_id").and_then(serde_json::Value::as_str);
        let servers = gateway.get("servers").and_then(serde_json::Value::as_array);
        let active = servers.and_then(|servers| {
            servers.iter().find(|server| {
                active_id.is_some() && server.get("id").and_then(serde_json::Value::as_str) == active_id
            }).or_else(|| servers.first())
        });
        let Some(gateway) = active.unwrap_or(gateway).as_object() else {
            return;
        };

        if let Some(host) = gateway.get("host").and_then(serde_json::Value::as_str) {
            let host = host.trim();
            if !host.is_empty() {
                self.host = host.to_string();
            }
        }

        if let Some(port) = gateway.get("port").and_then(serde_json::Value::as_u64)
            && let Ok(port) = u16::try_from(port)
            && port != 0
        {
            self.port = port;
        }

        self.skey = gateway_optional_string(gateway.get("skey"))
            .or_else(|| gateway_optional_string(gateway.get("bearer_token")));
        if let Some(platform_id) = gateway_optional_string(gateway.get("platform_id")) {
            self.platform_id = platform_id;
        }
        if let Some(company_id) = gateway_optional_string(gateway.get("company_id")) {
            self.company_id = company_id;
        }
        if let Some(user_id) = gateway_optional_string(gateway.get("user_id")) {
            self.user_id = user_id;
        }
    }

    fn auth(&self) -> Option<GatewayAuth> {
        let auth = GatewayAuth { skey: self.skey.clone() };

        if auth.skey.is_none() { None } else { Some(auth) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewaySessionSeed {
    id: Option<String>,
    directory: PathBuf,
    scope: Option<String>,
    title: Option<String>,
}

impl GatewaySessionSeed {
    pub fn new(directory: PathBuf) -> Self {
        Self { id: None, directory, scope: None, title: None }
    }

    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn scope(&self) -> Option<&str> {
        self.scope.as_deref()
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn with_id(mut self, id: Option<String>) -> Self {
        self.id = normalize_optional_string(id);
        self
    }

    pub fn with_scope(mut self, scope: Option<String>) -> Self {
        self.scope = normalize_optional_string(scope);
        self
    }

    pub(crate) fn with_title(mut self, title: Option<String>) -> Self {
        self.title = normalize_optional_string(title);
        self
    }
}

#[derive(Debug, Clone)]
pub struct GatewayUiRuntime {
    client: GatewayClient,
    session: GatewaySessionSeed,
}

impl GatewayUiRuntime {
    pub fn new(client: GatewayClient, session: GatewaySessionSeed) -> Self {
        Self { client, session }
    }

    pub fn from_endpoint(
        endpoint: GatewayEndpoint,
        session: GatewaySessionSeed,
    ) -> Result<Self, String> {
        let client = GatewayClient::new(endpoint)?;
        Ok(Self::new(client, session))
    }

    pub fn client(&self) -> &GatewayClient {
        &self.client
    }

    pub fn endpoint(&self) -> &GatewayEndpoint {
        self.client.endpoint()
    }

    pub fn session(&self) -> &GatewaySessionSeed {
        &self.session
    }

    pub fn directory(&self) -> &Path {
        self.session.directory()
    }

    pub fn scope(&self) -> Option<&str> {
        self.session.scope()
    }

    pub fn title(&self) -> Option<&str> {
        self.session.title()
    }

    pub fn session_id(&self) -> Option<&str> {
        self.session.id()
    }

    pub fn bind_session_seed(
        &mut self,
        session_id: Option<String>,
        scope: Option<String>,
        title: Option<String>,
    ) {
        self.session = self.session.clone().with_id(session_id).with_scope(scope).with_title(title);
    }

    pub fn rebind_validated_directory(&mut self, path: &Path) -> Result<PathBuf, String> {
        let canonical = path
            .canonicalize()
            .map_err(|error| format!("cannot resolve directory {}: {error}", path.display()))?;
        if !canonical.is_dir() {
            return Err(format!("target is not a directory: {}", canonical.display()));
        }
        self.session = GatewaySessionSeed::new(canonical.clone());
        Ok(canonical)
    }

    pub(crate) async fn resolve_project_directory(
        &self,
        directory: &Path,
        create_if_missing: bool,
    ) -> Result<ProjectDto, String> {
        let directory =
            directory.to_str().ok_or_else(|| "project directory is not valid UTF-8".to_string())?;
        let request = ResolveProjectRequest { directory: directory.to_string(), create_if_missing };
        gateway_project::GatewayProjectClient::new(self.client.transport().clone()).project_resolve(self.endpoint().tenant_scope(), &request)
            .await
            .map(|response| response.project)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn resolve_project_directory_blocking(
        &self,
        directory: &Path,
        create_if_missing: bool,
    ) -> Result<ProjectDto, String> {
        block_on_gateway(self.resolve_project_directory(directory, create_if_missing))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn agent_scheduler_scope_blocking(&self) -> Result<AgentSchedulerScopeDto, String> {
        let project = self.resolve_project_directory_blocking(self.directory(), false)?;
        let project_scope = ProjectScope::new(self.endpoint().tenant_scope().clone(), project.id)
            .map_err(|error| error.to_string())?;
        Ok(AgentSchedulerScopeDto::new(project_scope))
    }

    pub(crate) fn prepare_stream_request(
        &self,
        body: &GatewayChatStreamRequest,
    ) -> GatewayChatStreamRequest {
        let mut body = body.clone();
        if body.session_id.is_none()
            && let Some(session_id) = self.session_id()
        {
            body.session_id = Some(SessionId::from(session_id));
        }
        body
    }

    pub fn resolve_session_id<'a>(
        &'a self,
        session_id: Option<&'a str>,
    ) -> Result<&'a str, String> {
        normalize_optional_str_ref(session_id)
            .or_else(|| self.session_id())
            .ok_or_else(|| "gateway runtime session id is required".to_string())
    }

    pub fn directory_value(&self) -> Option<String> {
        runtime_directory_value(self.directory())
    }

    pub async fn enabled_acp_backend_keys(&self) -> Result<Vec<String>, String> {
        let catalog =
            gateway_config::GatewayConfigClient::new(self.client.transport().clone()).global_acp_config_get::<HashMap<String, AcpAgentConfig>>().await?;
        let config = gateway_config::GatewayConfigClient::new(self.client.transport().clone()).global_config_get().await?;
        Ok(resolve_enabled_acp_backend_keys(&catalog, &config))
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[cfg(test)]
    pub(crate) fn enabled_acp_backend_keys_blocking(&self) -> Result<Vec<String>, String> {
        block_on_gateway(self.enabled_acp_backend_keys())
    }
}

const DEFAULT_ENABLED_ACP_BACKENDS: &[&str] =
    &["claude", "gemini", "opencode", "codex", "antigravity", "openclaw", "copilot"];

fn resolve_enabled_acp_backend_keys(
    catalog: &HashMap<String, AcpAgentConfig>,
    config: &serde_json::Value,
) -> Vec<String> {
    let configured = config
        .get("acp")
        .and_then(serde_json::Value::as_object)
        .map(|entries| {
            entries
                .iter()
                .filter(|(_, value)| !value.is_null())
                .map(|(key, _)| key.clone())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut keys = if configured.is_empty() {
        DEFAULT_ENABLED_ACP_BACKENDS
            .iter()
            .filter(|key| catalog.contains_key(**key))
            .map(|key| (*key).to_string())
            .collect()
    } else {
        configured
    };
    fn sort_key(key: &str) -> (&str, bool) {
        match key {
            "antigravity" => ("codex", true),
            key => (key, false),
        }
    }
    keys.sort_by(|left, right| sort_key(left).cmp(&sort_key(right)));
    keys.dedup();
    keys
}

#[cfg(not(target_arch = "wasm32"))]
pub fn block_on_gateway<F, T>(future: F) -> Result<T, String>
where
    F: Future<Output = Result<T, String>>,
{
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => tokio::task::block_in_place(|| handle.block_on(future)),
        Err(_) => {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|err| err.to_string())?;
            runtime.block_on(future)
        }
    }
}

pub(crate) fn annotate_gateway_transport_error(
    error: String,
    endpoint: &GatewayEndpoint,
) -> String {
    let message = normalize_optional_string(Some(error))
        .unwrap_or_else(|| "gateway request failed".to_string());

    if !looks_like_gateway_transport_error(message.as_str()) {
        return message;
    }

    format!(
        "{message}. Gateway endpoint {} is unavailable. Start it with `shiju gateway --host {} --port {}` and retry.",
        endpoint.describe(),
        endpoint.normalized_host(),
        endpoint.port
    )
}

fn gateway_optional_string(value: Option<&serde_json::Value>) -> Option<String> {
    value
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
}

fn normalize_optional_string(value: Option<String>) -> Option<String> {
    value.map(|value| value.trim().to_string()).filter(|value| !value.is_empty())
}

fn looks_like_gateway_transport_error(message: &str) -> bool {
    let normalized = message.trim().to_ascii_lowercase();
    normalized.contains("error sending request")
        || normalized.contains("gateway preflight failed")
        || normalized.contains("connection refused")
        || normalized.contains("tcp connect error")
        || normalized.contains("dns error")
        || normalized.contains("couldn't connect to server")
}

pub fn normalize_optional_str_ref(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

fn runtime_directory_value(directory: &Path) -> Option<String> {
    let directory = directory.to_string_lossy();
    let directory = directory.trim();
    if directory.is_empty() { None } else { Some(directory.to_string()) }
}
fn cancelled_by_consumer_terminal() -> UiRuntimeTerminalEvent {
    UiRuntimeTerminalEvent::Cancelled {
        reason: Some("cancel requested; stream stopped after the next runtime event".to_string()),
        usage: None,
        message_id: None,
        parent_message_id: None,
    }
}

fn finalize_stream_terminal(
    result: Result<(), String>,
    terminal: Option<UiRuntimeTerminalEvent>,
) -> UiRuntimeTerminalEvent {
    if let Some(terminal) = terminal {
        return terminal;
    }

    match result {
        Ok(()) => {
            UiRuntimeTerminalEvent::Error("gateway stream closed before terminal event".to_string())
        }
        Err(err) => terminal_from_error_message(err),
    }
}

mod stream;
#[cfg(not(target_arch = "wasm32"))]
mod process;

#[cfg(test)]
#[path = "gateway_tests.rs"]
mod gateway_tests;

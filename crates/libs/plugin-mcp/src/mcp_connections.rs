use super::connection_host::{ConnectionHost, MountLease};
use super::mcp_connection_settings::{ConnectionSettings, settings};
use agent_client_protocol::McpServer;
use anyhow::{Context, Result, bail};
use rmcp::service::{Peer, RoleClient};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    future::Future,
    path::Path,
    pin::Pin,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};
use tokio::sync::{Mutex as AsyncMutex, Semaphore};
use tokio_util::sync::CancellationToken;

pub const DEFAULT_TOOL_REFRESH_TTL: Duration = Duration::from_secs(30);

type RunningPeer = mcp_client::RunningMcpPeer;
type PeerFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;
struct Entry {
    configuration: String,
    connection: String,
    source_root: Option<std::path::PathBuf>,
    closed: CancellationToken,
    client: Arc<AsyncMutex<Option<Arc<RunningPeer>>>>,
    serial: Arc<Semaphore>,
    catalogs: Mutex<std::sync::Weak<mcp_client::notifications::McpCatalogs>>,
}
impl Drop for Entry {
    fn drop(&mut self) {
        self.closed.cancel();
    }
}
#[derive(Default)]
pub(super) struct State {
    pub(super) closed: bool,
    pub(super) allowed: Option<HashMap<String, String>>,
    entries: HashMap<String, Arc<Entry>>,
    required_failure: Option<String>,
    pub(super) tool_sources: HashMap<String, super::mcp_catalog_refresh::Source>,
}

#[cfg(not(target_arch = "wasm32"))]
impl State {
    pub(super) fn retire_managed_server(&mut self, server: &McpServer) {
        let name = mcp_client::server_name(server);
        if self.entries.get(name).is_some_and(|entry| {
            configuration_key(server).is_ok_and(|key| key == entry.configuration)
        }) {
            self.entries.remove(name);
        }
    }
}
pub struct McpSessionConnections {
    pub(super) state: Mutex<State>,
    pub(super) host: Arc<dyn ConnectionHost>,
    pub(super) tool_refresh: AsyncMutex<()>,
    pub(super) tool_refresh_ttl: Duration,
    pub form_owner: Option<super::mcp_elicitation::FormOwner>,
    pub acp_mounts: Option<Arc<dyn MountLease>>,
}

fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        let workers =
            std::thread::available_parallelism().map(|count| count.get().clamp(2, 4)).unwrap_or(2);
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(workers)
            .thread_name("mcp-connections")
            .enable_all()
            .build()
            .expect("failed to create MCP connection runtime")
    })
}
struct AbortOnDrop(tokio::task::AbortHandle);
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}
struct ActivePeer {
    entry: Arc<Entry>,
    client: Arc<RunningPeer>,
    keep: bool,
}
impl Drop for ActivePeer {
    fn drop(&mut self) {
        if !self.keep {
            self.client.service().catalogs.close();
            let entry = Arc::clone(&self.entry);
            let client = Arc::clone(&self.client);
            if let Ok(mut guard) = entry.client.try_lock() {
                if guard.as_ref().is_some_and(|current| Arc::ptr_eq(current, &client)) {
                    guard.take();
                }
            } else {
                runtime().spawn(async move {
                    let mut guard = entry.client.lock().await;
                    if guard.as_ref().is_some_and(|current| Arc::ptr_eq(current, &client)) {
                        guard.take();
                    }
                });
            }
        }
    }
}
pub fn configuration_key(server: &McpServer) -> Result<String> {
    Ok(hex::encode(Sha256::digest(serde_json::to_vec(server)?)))
}
fn connection_key(
    host: &dyn ConnectionHost,
    server: &McpServer,
    configuration: &str,
    oauth: Option<&str>,
) -> Result<String> {
    let mut hash = Sha256::new();
    hash.update(configuration);
    match server {
        McpServer::Stdio(server) => {
            if let Some(cwd) = host.runtime_stdio_cwd(server)? {
                hash.update(cwd.as_os_str().as_encoded_bytes());
            }
        }
        McpServer::Http(server) => {
            if let Some(headers) = host.runtime_headers(server, oauth)? {
                for (key, value) in &headers {
                    hash.update(key.as_str());
                    hash.update([0]);
                    hash.update(value.as_bytes());
                    hash.update([0]);
                }
            }
        }
        _ => {}
    }
    Ok(hex::encode(hash.finalize()))
}
impl McpSessionConnections {
    pub fn new(host: Arc<dyn ConnectionHost>) -> Self {
        Self {
            host,
            state: Mutex::new(State::default()),
            tool_refresh: AsyncMutex::new(()),
            tool_refresh_ttl: DEFAULT_TOOL_REFRESH_TTL,
            form_owner: None,
            acp_mounts: None,
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn managed_selection_is_current(&self, server: &McpServer) -> Result<bool> {
        if let Some(mounts) = &self.acp_mounts
            && !mounts.is_current(mcp_client::server_name(server))?
        {
            return Ok(false);
        }
        self.host.selection_is_current(server, self.form_owner.as_ref().map(|owner| &owner.tenant))
    }

    pub fn for_form_owner(
        host: Arc<dyn ConnectionHost>,
        owner: super::mcp_elicitation::FormOwner,
    ) -> Self {
        Self {
            host,
            form_owner: Some(owner),
            state: Mutex::new(State::default()),
            tool_refresh: AsyncMutex::new(()),
            tool_refresh_ttl: DEFAULT_TOOL_REFRESH_TTL,
            acp_mounts: None,
        }
    }

    pub fn with_acp_mounts(mut self, acp_mounts: Option<Arc<dyn MountLease>>) -> Self {
        self.acp_mounts = acp_mounts;
        self
    }

    pub fn with_tool_refresh_ttl(mut self, ttl: Duration) -> Self {
        self.tool_refresh_ttl = ttl;
        self
    }

    pub(super) fn live_catalogs(
        &self,
        server: &McpServer,
    ) -> Option<Arc<mcp_client::notifications::McpCatalogs>> {
        let state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let entry = state.entries.get(mcp_client::server_name(server))?;
        entry.catalogs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).upgrade()
    }

    pub async fn list_tools(
        &self,
        server: &McpServer,
        timeout: Option<Duration>,
    ) -> Result<Vec<rmcp::model::Tool>> {
        self.with_client_context(server, timeout, |client, _, initial_tools| {
            Box::pin(async move {
                let tools = match initial_tools {
                    Some(tools) => tools,
                    None => client.service().catalogs.tools(client.peer()).await?,
                };
                Ok(tools.as_ref().clone())
            })
        })
        .await
    }
    pub fn tool_revision(&self, server: &McpServer) -> Option<u64> {
        let state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let entry = state.entries.get(mcp_client::server_name(server))?;
        let catalogs =
            entry.catalogs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).upgrade()?;
        Some(catalogs.tools_revision())
    }
    pub fn tool_binding(
        &self,
        server: &McpServer,
    ) -> Option<mcp_client::notifications::ToolCatalogBinding> {
        let state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let entry = state.entries.get(mcp_client::server_name(server))?;
        let catalogs =
            entry.catalogs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).upgrade()?;
        catalogs.binding()
    }
    pub fn synchronize(&self, servers: &[McpServer]) -> Result<()> {
        let mut allowed = HashMap::new();
        for server in servers {
            let name = mcp_client::server_name(server);
            if allowed.insert(name.to_owned(), configuration_key(server)?).is_some() {
                bail!("duplicate MCP server name in session");
            }
        }
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.entries.retain(|name, entry| {
            let keep = allowed.get(name) == Some(&entry.configuration);
            if !keep {
                entry.closed.cancel();
            }
            keep
        });
        state.allowed = Some(allowed);
        state.required_failure = None;
        Ok(())
    }
    pub fn record_required_failure(&self, name: &str) {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).required_failure =
            Some(format!("required MCP server '{name}' failed to initialize"));
    }
    pub fn ensure_ready(&self) -> Result<()> {
        let state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.closed {
            bail!("MCP session is closed");
        }
        if let Some(error) = &state.required_failure {
            bail!("{error}");
        }
        Ok(())
    }
    pub fn shutdown(&self) {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.closed = true;
        for (_, entry) in state.entries.drain() {
            entry.closed.cancel();
        }
    }
    pub fn close_plugin(&self, root: &Path) {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let removed = state
            .entries
            .iter()
            .filter(|(_, e)| e.source_root.as_deref() == Some(root))
            .map(|(name, _)| name.clone())
            .collect::<Vec<_>>();
        for name in removed {
            if let Some(entry) = state.entries.remove(&name) {
                entry.closed.cancel();
            }
            if let Some(allowed) = &mut state.allowed {
                allowed.remove(&name);
            }
        }
    }
    pub async fn with_peer<T>(
        &self,
        server: &McpServer,
        timeout: Option<Duration>,
        f: impl for<'a> FnOnce(&'a Peer<RoleClient>) -> PeerFuture<'a, T>,
    ) -> Result<T> {
        self.with_client(server, timeout, |client| f(client.peer())).await
    }
    pub async fn with_client<T>(
        &self,
        server: &McpServer,
        timeout: Option<Duration>,
        f: impl for<'a> FnOnce(&'a RunningPeer) -> PeerFuture<'a, T>,
    ) -> Result<T> {
        self.with_client_context(server, timeout, |client, _, _| f(client)).await
    }

    /// The initial list is available only to the operation that opened the connection.
    pub async fn with_client_context<T>(
        &self,
        server: &McpServer,
        timeout: Option<Duration>,
        f: impl for<'a> FnOnce(
            &'a RunningPeer,
            &'a ConnectionSettings,
            Option<Arc<Vec<rmcp::model::Tool>>>,
        ) -> PeerFuture<'a, T>,
    ) -> Result<T> {
        let abort = self.host.request_abort()?;
        if abort.as_ref().is_some_and(CancellationToken::is_cancelled) {
            bail!("MCP call cancelled");
        }
        #[cfg(not(target_arch = "wasm32"))]
        if !self.managed_selection_is_current(server)? {
            bail!("managed MCP runtime selection was revoked");
        }
        let settings = settings(server)?;
        let startup = timeout
            .or(settings.startup_timeout_ms.map(Duration::from_millis))
            .unwrap_or(mcp_client::catalog::DEFAULT_STARTUP_TIMEOUT);
        let call = timeout
            .or(settings.tool_timeout_ms.map(Duration::from_millis))
            .unwrap_or(Duration::from_secs(300));
        if startup.is_zero() || call.is_zero() {
            bail!("MCP timeouts must be positive");
        }
        let configuration = configuration_key(server)?;
        let name = mcp_client::server_name(server);
        {
            let state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.closed {
                bail!("MCP session is closed");
            }
            if state.allowed.as_ref().is_some_and(|a| a.get(name) != Some(&configuration)) {
                bail!("MCP server configuration is no longer enabled in this session");
            }
        }
        let oauth = match (server, self.form_owner.as_ref()) {
            (McpServer::Http(server), Some(owner)) => self.host.oauth_access(server, owner).await?,
            _ => None,
        };
        let connection =
            match connection_key(self.host.as_ref(), server, &configuration, oauth.as_deref()) {
                Ok(key) => hex::encode(Sha256::digest(serde_json::to_vec(&(key, oauth))?)),
                Err(error) => {
                    if let Some(entry) = self
                        .state
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .entries
                        .remove(name)
                    {
                        entry.closed.cancel();
                    }
                    return Err(error);
                }
            };
        if name.trim().is_empty() {
            bail!("MCP server name must not be empty");
        }
        let oauth_closed = match (server, self.form_owner.as_ref()) {
            (McpServer::Http(server), Some(owner)) => {
                self.host.oauth_cancellation(server, owner)?
            }
            _ => CancellationToken::new(),
        };
        let entry = {
            let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.closed {
                bail!("MCP session is closed");
            }
            if state.allowed.as_ref().is_some_and(|a| a.get(name) != Some(&configuration)) {
                bail!("MCP server configuration is no longer enabled in this session");
            }
            if state
                .entries
                .get(name)
                .is_some_and(|e| e.connection != connection || e.closed.is_cancelled())
            {
                state.entries.remove(name).expect("entry checked").closed.cancel();
            }
            state
                .entries
                .entry(name.to_owned())
                .or_insert_with(|| {
                    Arc::new(Entry {
                        configuration,
                        connection,
                        source_root: settings.source_root.clone(),
                        closed: oauth_closed,
                        client: Arc::new(AsyncMutex::new(None)),
                        serial: Arc::new(Semaphore::new(1)),
                        catalogs: Mutex::new(std::sync::Weak::new()),
                    })
                })
                .clone()
        };
        let (client, initial_tools) = {
            let mut slot = tokio::select! {
                biased;
                _ = entry.closed.cancelled() => bail!("MCP session connection was closed"),
                _ = async { match &abort { Some(token) => token.cancelled().await, None => std::future::pending().await } } => bail!("MCP call cancelled"),
                slot = entry.client.clone().lock_owned() => slot,
            };
            #[cfg(not(target_arch = "wasm32"))]
            if !self.managed_selection_is_current(server)? {
                bail!("managed MCP runtime selection was revoked");
            }
            if slot.as_ref().is_some_and(|c| c.peer().is_transport_closed())
                && let Some(stale) = slot.take()
            {
                stale.service().catalogs.close();
            }
            let mut initial_tools = None;
            if slot.is_none() {
                let startup_server = server.clone();
                let closed = entry.closed.child_token();
                let form_owner = self.form_owner.clone();
                let host = self.host.clone();
                let task = runtime().spawn(async move {
                    let client = tokio::time::timeout(
                        startup,
                        host.open_peer(startup_server, startup, closed, form_owner),
                    )
                    .await
                    .with_context(|| format!("MCP initialization timed out after {startup:?}"))??;
                    let capability =
                        client.peer_info().and_then(|info| info.capabilities.tools.as_ref());
                    let tools = if let Some(capability) = capability {
                        let list = client.service().catalogs.tools(client.peer());
                        let tools = tokio::time::timeout(startup, list)
                            .await
                            .with_context(|| {
                                format!("MCP initial tools/list timed out after {startup:?}")
                            })?
                            .context("failed to obtain initial MCP tool catalog")?;
                        // Notification-capable peers must recheck the catalog revision after startup.
                        (capability.list_changed != Some(true)).then_some(tools)
                    } else {
                        None
                    };
                    Ok::<_, anyhow::Error>((client, tools))
                });
                let _abort = AbortOnDrop(task.abort_handle());
                let (client, tools) = tokio::select! {
                    biased;
                    _ = entry.closed.cancelled() => bail!("MCP session connection was closed"),
                    _ = async { match &abort { Some(token) => token.cancelled().await, None => std::future::pending().await } } => bail!("MCP startup cancelled"),
                    result = task => match result.context("MCP connection task stopped").and_then(|result| result) {
                        Ok(ready) => ready,
                        Err(error) => {
                            if settings.required {
                                self.record_required_failure(name);
                            }
                            return Err(error);
                        }
                    },
                };
                #[cfg(not(target_arch = "wasm32"))]
                if !self.managed_selection_is_current(server)? {
                    entry.closed.cancel();
                    client.service().catalogs.close();
                    bail!("managed MCP runtime selection was revoked");
                }
                *entry.catalogs.lock().unwrap_or_else(std::sync::PoisonError::into_inner) =
                    Arc::downgrade(&client.service().catalogs);
                initial_tools = tools;
                *slot = Some(Arc::new(client));
            }
            (Arc::clone(slot.as_ref().expect("initialized MCP connection")), initial_tools)
        };
        let _serial_permit = if settings.supports_parallel_tool_calls == Some(false) {
            let permit = tokio::select! {
                biased;
                _ = entry.closed.cancelled() => bail!("MCP session connection was closed"),
                _ = async { match &abort { Some(token) => token.cancelled().await, None => std::future::pending().await } } => bail!("MCP call cancelled"),
                permit = entry.serial.clone().acquire_owned() => {
                    permit.context("MCP server serialization semaphore closed")?
                }
            };
            Some(permit)
        } else {
            None
        };
        let mut active =
            ActivePeer { entry: Arc::clone(&entry), client: Arc::clone(&client), keep: false };
        let result = tokio::select! {
            biased;
            _ = entry.closed.cancelled() => Err(anyhow::anyhow!("MCP session connection was closed")),
            _ = async { match &abort { Some(token) => token.cancelled().await, None => std::future::pending().await } } => Err(anyhow::anyhow!("MCP call cancelled")),
            result = tokio::time::timeout(call, f(client.as_ref(), &settings, initial_tools)) => result.context("MCP operation timed out")?,
        };
        let keep = result.is_ok() && !client.peer().is_transport_closed();
        if !keep {
            client.service().catalogs.close();
            let mut slot = entry.client.lock().await;
            if slot.as_ref().is_some_and(|current| Arc::ptr_eq(current, &client)) {
                slot.take();
            }
        }
        active.keep = true;
        result
    }
}
impl Drop for McpSessionConnections {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl session_port::SessionConnections for McpSessionConnections {
    fn shutdown(&self) {
        self.shutdown();
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "mcp_connections_perf_tests.rs"]
mod mcp_connections_perf_tests;

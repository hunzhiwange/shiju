use super::*;
use crate::factory::{ConstructionContext, FactoryHost, ToolConstruction};
use crate::tool_search::{ContextToolSearchTool, SearchHost, ToolDiscoverySession};
use agent_client_protocol::{McpServer, McpServerHttp, McpServerStdio};
use agent_config::runtime_schema::DelegateAgentConfig;
use mcp_client::{FormOwner, RunningMcpPeer};
use plugin_mcp::connection_host::{ConnectionHost, HostFuture};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use tool_context::PermissionDecision;
use tool_types::{ToolResult, ToolSpec};

static TEST_GUARD: Mutex<()> = Mutex::new(());
static CONSTRUCT_CALLS: AtomicUsize = AtomicUsize::new(0);
static PROJECT_SKILLS_CALLS: AtomicUsize = AtomicUsize::new(0);
static MCP_CONFIG_CALLS: AtomicUsize = AtomicUsize::new(0);
static CONFIG_LOAD_CALLS: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone)]
struct CountingHost;

tokio::task_local! {
    static COUNTING_CONTEXT: Arc<ToolUseContext<CountingHost>>;
}

struct NoopConnectionHost;

impl ConnectionHost for NoopConnectionHost {
    fn request_abort(&self) -> anyhow::Result<Option<CancellationToken>> {
        Ok(None)
    }
    fn runtime_stdio_cwd(&self, _: &McpServerStdio) -> anyhow::Result<Option<PathBuf>> {
        Ok(None)
    }
    fn runtime_headers(
        &self,
        _: &McpServerHttp,
        _: Option<&str>,
    ) -> anyhow::Result<Option<reqwest_012::header::HeaderMap>> {
        anyhow::bail!("no http in counting host")
    }
    fn oauth_access<'a>(
        &'a self,
        _: &'a McpServerHttp,
        _: &'a FormOwner,
    ) -> HostFuture<'a, Option<String>> {
        Box::pin(async { anyhow::bail!("no oauth in counting host") })
    }
    fn oauth_cancellation(
        &self,
        _: &McpServerHttp,
        _: &FormOwner,
    ) -> anyhow::Result<CancellationToken> {
        anyhow::bail!("no oauth in counting host")
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn selection_is_current(
        &self,
        _: &McpServer,
        _: Option<&vw_api_transport::TenantScope>,
    ) -> anyhow::Result<bool> {
        Ok(true)
    }
    fn open_peer(
        &self,
        _: McpServer,
        _: Duration,
        _: CancellationToken,
        _: Option<FormOwner>,
    ) -> HostFuture<'_, RunningMcpPeer> {
        Box::pin(async { anyhow::bail!("no mcp peer in counting host") })
    }
    fn discover<'a>(
        &'a self,
        _: McpServer,
        _: acp_config::McpServerManagement,
        _: &'a [&'a str],
        _: Arc<McpSessionConnections>,
    ) -> HostFuture<'a, Vec<Arc<dyn Tool>>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn revoke_app(&self, _: &vw_api_transport::TenantScope, _: &str, _: &Path) {}
}

#[allow(unused_variables)]
impl ContextHost for CountingHost {
    type SessionSkillSources = ();
    type AsyncHooks = ();
    type EffectiveDefaults = agent_defaults::EffectiveDefaults;
    type PluginSessionSnapshot = ();
    type ToolDiscoverySession = ToolDiscoverySession;
    type ToolCatalogSnapshot = crate::catalog::ToolCatalogSnapshot;
    type ToolCatalog = crate::catalog::ToolCatalog;
    type InvokedSkillRecord = ();
    type ApprovalManager = agent_approval::ApprovalManager;
    type HookRunner = agent_hooks::HookRunner;
    type SecurityPolicy = SecurityPolicy;
    type Observer = agent_observability::NoopObserver;
    type ImageAssetId = ();
    type ImageAssetScope = ();

    fn task_local() -> &'static tokio::task::LocalKey<Arc<ToolUseContext<Self>>> {
        &COUNTING_CONTEXT
    }
    fn current_tenant_scope() -> vw_api_transport::TenantScope {
        vw_api_transport::TenantScope::new("test-platform", "runtime-perf").unwrap()
    }
    fn permission_action(
        policy: &Self::EffectiveDefaults,
        permission: &str,
        aliases: &[String],
        pattern: &str,
    ) -> permission_types::Action {
        policy.permission_action_with_aliases(permission, aliases, pattern)
    }
    fn catalog_authorizes(catalog: &Self::ToolCatalogSnapshot, id: &str) -> bool {
        catalog.authorizes(id)
    }
    fn discovery_authorizes(discovery: &Self::ToolDiscoverySession, id: &str) -> bool {
        discovery.authorizes(id)
    }
    fn catalog_registry(_: &Self::ToolCatalogSnapshot) -> Vec<Box<dyn Tool>> {
        Vec::new()
    }
    fn security_workspace(security: &Self::SecurityPolicy) -> PathBuf {
        security.workspace_dir.clone()
    }
    fn image_scope_key(_: &Self::ImageAssetScope) -> String {
        String::new()
    }
    fn image_id_str(_: &Self::ImageAssetId) -> &str {
        ""
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn use_lease(_: &Path) -> anyhow::Result<Option<std::fs::File>> {
        Ok(None)
    }
    fn ensure_ready(_: &ToolUseContext<Self>) -> anyhow::Result<()> {
        Ok(())
    }
    fn needs_approval(_: &ToolUseContext<Self>, _: &str) -> bool {
        false
    }
    fn can_act(security: &Self::SecurityPolicy) -> bool {
        security.can_act()
    }
    fn is_path_allowed(security: &Self::SecurityPolicy, path: &str) -> bool {
        security.is_path_allowed(path)
    }
    fn shell_security_decision(
        _: &str,
        _: Value,
        _: &Self::SecurityPolicy,
        _: &str,
        _: bool,
    ) -> PermissionDecision {
        unreachable!("shell not used")
    }
    async fn permission_hook<'a>(
        _: &'a Self::HookRunner,
        _: &'a str,
        _: &'a Value,
    ) -> anyhow::Result<Option<bool>> {
        Ok(None)
    }
    fn record_approval(
        _: &Self::ApprovalManager,
        _: &str,
        _: &Value,
        _: tool_context::approval::ApprovalResponse,
        _: &str,
    ) {
    }
    fn prompt_cli(
        _: &Self::ApprovalManager,
        _: &tool_context::approval::ApprovalRequest,
    ) -> tool_context::approval::ApprovalResponse {
        unreachable!("prompt_cli not used")
    }
    fn create_pending(
        _: &Self::ApprovalManager,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: Option<String>,
        _: Value,
        _: Option<String>,
        _: Option<String>,
    ) -> String {
        unreachable!("create_pending not used")
    }
    fn reject_pending(_: &Self::ApprovalManager, _: &str, _: &str, _: &str, _: &str) {}
    async fn await_approval<'a>(
        _: &'a Self::ApprovalManager,
        _: &'a str,
        _: &'a str,
        _: &'a str,
        _: &'a str,
        _: Option<&'a CancellationToken>,
    ) -> tool_context::approval::ApprovalResponse {
        unreachable!("await_approval not used")
    }
    async fn pre_hook(
        _: &Self::HookRunner,
        _: String,
        _: Value,
    ) -> tool_context::hooks::PreHookOutcome {
        unreachable!("pre_hook not used")
    }
    async fn post_hook<'a>(_: &'a Self::HookRunner, _: &'a str, _: &'a ToolResult, _: Duration) {}
}

impl tool_mcp::McpToolHost for CountingHost {
    type Connections = McpSessionConnections;
    fn new_connections() -> Self::Connections {
        McpSessionConnections::new(Arc::new(NoopConnectionHost))
    }
    async fn load_config(_: Option<&Path>) -> anyhow::Result<acp_config::ResolvedAcpxConfig> {
        anyhow::bail!("unused")
    }
    fn connection_required(_: &McpServer) -> anyhow::Result<bool> {
        Ok(false)
    }
    fn missing_executable(_: &McpServer) -> anyhow::Result<Option<(String, String)>> {
        Ok(None)
    }
    fn tool_allowed(_: &McpServer, _: &str) -> anyhow::Result<bool> {
        Ok(true)
    }
    fn tool_binding(
        _: &Self::Connections,
        _: &McpServer,
    ) -> Option<mcp_client::ToolCatalogBinding> {
        None
    }
    async fn with_client<T: Send, F>(_: &McpServer, _: Option<Duration>, _: F) -> anyhow::Result<T>
    where
        F: for<'a> FnOnce(&'a RunningMcpPeer) -> tool_mcp::ClientFuture<'a, T> + Send,
    {
        anyhow::bail!("unused")
    }
    async fn with_connection<T: Send, F>(
        _: &Self::Connections,
        _: &McpServer,
        _: Option<Duration>,
        _: F,
    ) -> anyhow::Result<T>
    where
        F: for<'a> FnOnce(&'a RunningMcpPeer) -> tool_mcp::ClientFuture<'a, T> + Send,
    {
        anyhow::bail!("unused")
    }
    fn app_resource<'a>(_: &'a RunningMcpPeer, _: &'a mut Value) -> tool_mcp::ClientFuture<'a, ()> {
        Box::pin(async { anyhow::bail!("unused") })
    }
    fn call_resource<'a>(
        _: &'a acp_config::ResolvedAcpxConfig,
        _: &'a Arc<Self::Connections>,
        _: Value,
    ) -> tool_mcp::ClientFuture<'a, ToolCallResult> {
        Box::pin(async { anyhow::bail!("unused") })
    }
}

struct StubTool(&'static str);

#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
impl Tool for StubTool {
    fn name(&self) -> &str {
        self.0
    }
    fn description(&self) -> &str {
        "stub"
    }
    fn parameters_schema(&self) -> Value {
        json!({"type": "object"})
    }
    async fn execute(&self, args: Value) -> anyhow::Result<ToolResult> {
        Ok(ToolResult {
            success: true,
            output: format!("{}:{}", self.0, args["msg"].as_str().unwrap_or("")),
            error: None,
        })
    }
}

struct CountingUnusedTool {
    spec_calls: Arc<AtomicUsize>,
}

#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
impl Tool for CountingUnusedTool {
    fn name(&self) -> &str {
        "unused_a"
    }
    fn description(&self) -> &str {
        "unused"
    }
    fn parameters_schema(&self) -> Value {
        json!({"type": "object"})
    }
    fn spec(&self) -> ToolSpec {
        self.spec_calls.fetch_add(1, Ordering::SeqCst);
        ToolSpec::new(self.name(), self.description(), self.parameters_schema())
    }
    async fn execute(&self, _: Value) -> anyhow::Result<ToolResult> {
        unreachable!("unused tool must not be called")
    }
}

struct FastEchoTool {
    spec_calls: Arc<AtomicUsize>,
}

#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
impl Tool for FastEchoTool {
    fn name(&self) -> &str {
        "fast_echo"
    }
    fn description(&self) -> &str {
        "fast echo"
    }
    fn parameters_schema(&self) -> Value {
        json!({"type": "object", "properties": {"msg": {"type": "string"}}})
    }
    fn is_read_only(&self) -> bool {
        true
    }
    fn spec(&self) -> ToolSpec {
        self.spec_calls.fetch_add(1, Ordering::SeqCst);
        ToolSpec::new(self.name(), self.description(), self.parameters_schema())
            .with_read_only(true)
            .with_concurrency_safe(true)
    }
    async fn execute(&self, args: Value) -> anyhow::Result<ToolResult> {
        Ok(ToolResult {
            success: true,
            output: format!("echo:{}", args["msg"].as_str().unwrap_or("")),
            error: None,
        })
    }
}

impl FactoryHost for CountingHost {
    fn block_on<F: std::future::Future + Send>(future: F) -> F::Output
    where
        F::Output: Send,
    {
        std::thread::scope(|s| {
            s.spawn(|| {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap()
                    .block_on(future)
            })
            .join()
            .unwrap()
        })
    }
    fn construct(_: ToolConstruction, _: &ConstructionContext<'_>) -> Arc<dyn Tool> {
        CONSTRUCT_CALLS.fetch_add(1, Ordering::SeqCst);
        Arc::new(StubTool("rebuilt"))
    }
    fn batch(_: Arc<Vec<Arc<dyn Tool>>>) -> Arc<dyn Tool> {
        Arc::new(StubTool("batch"))
    }
    fn search_tool(catalog: &ToolDiscoveryCatalog) -> Arc<dyn Tool> {
        Arc::new(ContextToolSearchTool::<Self>::new(catalog))
    }
    fn agent_tool(
        _: HashMap<String, DelegateAgentConfig>,
        _: Option<String>,
        _: PathBuf,
        _: Option<tool_agents::agent_tool::AgentToolChildSessionCreatedCallback>,
    ) -> Arc<dyn Tool> {
        Arc::new(StubTool("AgentTool"))
    }
    fn project_scope(_: &Path) -> Option<String> {
        None
    }
    fn project_skills(_: &Path, _: &Config) -> Vec<String> {
        PROJECT_SKILLS_CALLS.fetch_add(1, Ordering::SeqCst);
        Vec::new()
    }
    fn connections_for_factory(_: &Path, _: Option<&str>) -> Arc<McpSessionConnections> {
        Arc::new(<Self as tool_mcp::McpToolHost>::new_connections())
    }
    fn load_runtime_mcp_config(workspace: &Path) -> anyhow::Result<acp_config::ResolvedAcpxConfig> {
        MCP_CONFIG_CALLS.fetch_add(1, Ordering::SeqCst);
        Ok(Self::block_on(acp_config::load_resolved_config_from_paths(
            workspace.join("missing-global.json"),
            workspace.join(".vwacprc.json"),
        ))?)
    }
    #[cfg(unix)]
    fn native_tools(_: Option<&str>) -> Vec<Arc<dyn Tool>> {
        Vec::new()
    }
}

impl RuntimeHost for CountingHost {
    async fn load_project_config(
        _: &vw_api_transport::TenantScope,
        workspace: &Path,
    ) -> anyhow::Result<Config> {
        CONFIG_LOAD_CALLS.fetch_add(1, Ordering::SeqCst);
        Ok(Config {
            workspace_dir: workspace.to_path_buf(),
            config_path: workspace.join(".vibewindow.json"),
            ..Config::default()
        })
    }
    fn mcp_connections(_: &str, _: &Path) -> Arc<McpSessionConnections> {
        Arc::new(<Self as tool_mcp::McpToolHost>::new_connections())
    }
    fn discovery_state(
        discovery: &Self::ToolDiscoverySession,
    ) -> &tool_catalog::tool_search::ToolDiscoverySession {
        discovery
    }
    fn register_app(
        _: &ToolRuntimeContext<Self>,
        _: &str,
        _: &mut ToolCallResult,
    ) -> anyhow::Result<()> {
        Ok(())
    }
}

impl SearchHost for CountingHost {
    fn search_session(context: &ToolUseContext<Self>) -> Option<Arc<ToolDiscoverySession>> {
        context.tool_discovery()
    }
    fn record_search(_: &ToolUseContext<Self>, _: Value) {}
}

fn reset_counters() {
    CONSTRUCT_CALLS.store(0, Ordering::SeqCst);
    PROJECT_SKILLS_CALLS.store(0, Ordering::SeqCst);
    MCP_CONFIG_CALLS.store(0, Ordering::SeqCst);
    CONFIG_LOAD_CALLS.store(0, Ordering::SeqCst);
}

#[test]
fn execute_tool_call_with_session_tools_skips_factory_rebuild_and_enforces_discovery() {
    let _lock = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
    reset_counters();

    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path().display().to_string();
    let unused_spec_calls = Arc::new(AtomicUsize::new(0));
    let echo_spec_calls = Arc::new(AtomicUsize::new(0));

    let echo_tool = Arc::new(FastEchoTool { spec_calls: Arc::clone(&echo_spec_calls) });
    let unused_tool: Arc<dyn Tool> =
        Arc::new(CountingUnusedTool { spec_calls: Arc::clone(&unused_spec_calls) });
    let session_tools = SessionToolset::new(vec![unused_tool, echo_tool as Arc<dyn Tool>]);
    let security = Arc::new(SecurityPolicy {
        workspace_dir: dir.path().to_path_buf(),
        ..SecurityPolicy::default()
    });
    let tuc = ToolUseContext::<CountingHost>::new("fast-session", Some(root.clone()))
        .with_security(security.clone());
    let ctx = ToolRuntimeContext::<CountingHost>::new("fast-session", Some(root.clone()))
        .with_tool_use_context(tuc)
        .with_session_tools(session_tools);

    // Reset after SessionToolset::new (which reads specs once to build snapshot).
    unused_spec_calls.store(0, Ordering::SeqCst);
    echo_spec_calls.store(0, Ordering::SeqCst);
    reset_counters();

    let result = execute_tool_call("fast_echo", r#"{"msg":"hi"}"#, &ctx).unwrap();
    assert!(result.is_success());
    assert_eq!(result.model_text(), "echo:hi");
    assert_eq!(CONSTRUCT_CALLS.load(Ordering::SeqCst), 0, "must not rebuild builtin tools");
    assert_eq!(PROJECT_SKILLS_CALLS.load(Ordering::SeqCst), 0, "must not rescan project skills");
    assert_eq!(MCP_CONFIG_CALLS.load(Ordering::SeqCst), 0, "must not reload MCP config");
    assert_eq!(
        CONFIG_LOAD_CALLS.load(Ordering::SeqCst),
        0,
        "must reuse injected security policy without reloading config"
    );
    assert_eq!(
        unused_spec_calls.load(Ordering::SeqCst),
        0,
        "fast path must not call spec() on unrelated session tools"
    );

    // Discovery denial must still fail closed without rebuilding tools.
    let denied_discovery = Arc::new(ToolDiscoverySession::new(Vec::new()));
    let denied_ctx = ctx.clone().with_tool_use_context(
        ToolUseContext::<CountingHost>::new("fast-session", Some(root.clone()))
            .with_security(security)
            .with_tool_discovery(denied_discovery),
    );
    let err = execute_tool_call("fast_echo", r#"{"msg":"blocked"}"#, &denied_ctx)
        .expect_err("unauthorized tool must be rejected even on session fast path");
    assert!(err.message().contains("Unknown tool"));
    assert_eq!(CONSTRUCT_CALLS.load(Ordering::SeqCst), 0);

    // Bound app tool fast path must also skip factory rebuild.
    let bound = execute_bound_app_tool("fast_echo", r#"{"msg":"bound"}"#, &ctx).unwrap();
    assert_eq!(bound.model_text(), "echo:bound");
    assert_eq!(CONSTRUCT_CALLS.load(Ordering::SeqCst), 0);
}

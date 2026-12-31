use super::*;
use agent_client_protocol::{McpServer, McpServerHttp, McpServerStdio};
use mcp_client::{FormOwner, RunningMcpPeer};
use plugin_mcp::connection_host::{ConnectionHost, HostFuture};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use tool_context::{PermissionDecision, context::ToolUseContext, host::ContextHost};
use tool_types::{ToolCallResult, ToolResult, ToolSpec};

#[derive(Clone)]
struct McpPerfHost;

tokio::task_local! {
    static MCP_PERF_CONTEXT: Arc<ToolUseContext<McpPerfHost>>;
}

struct PerfWireHost;

impl mcp_client::client::ClientHost for PerfWireHost {
    fn runtime_stdio_cwd(&self, _: &McpServerStdio) -> anyhow::Result<Option<PathBuf>> {
        Ok(None)
    }
    fn http_headers<'a>(
        &'a self,
        _: &'a McpServerHttp,
        _: Option<&'a FormOwner>,
    ) -> HostFuture<'a, Option<reqwest_012::header::HeaderMap>> {
        Box::pin(async { Ok(None) })
    }
    fn request_elicitation(
        &self,
        _: FormOwner,
        _: String,
        _: rmcp::model::CreateElicitationRequestParam,
        _: CancellationToken,
        _: CancellationToken,
        _: Option<Value>,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = Result<rmcp::model::CreateElicitationResult, rmcp::model::ErrorData>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async { panic!("perf wire host does not elicit") })
    }
}

impl ConnectionHost for PerfWireHost {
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
        anyhow::bail!("perf wire host only uses stdio")
    }
    fn oauth_access<'a>(
        &'a self,
        _: &'a McpServerHttp,
        _: &'a FormOwner,
    ) -> HostFuture<'a, Option<String>> {
        Box::pin(async { anyhow::bail!("perf wire host has no oauth") })
    }
    fn oauth_cancellation(
        &self,
        _: &McpServerHttp,
        _: &FormOwner,
    ) -> anyhow::Result<CancellationToken> {
        anyhow::bail!("perf wire host has no oauth")
    }
    fn selection_is_current(
        &self,
        _: &McpServer,
        _: Option<&vw_api_transport::TenantScope>,
    ) -> anyhow::Result<bool> {
        Ok(true)
    }
    fn open_peer(
        &self,
        server: McpServer,
        startup: Duration,
        closed: CancellationToken,
        owner: Option<FormOwner>,
    ) -> HostFuture<'_, RunningMcpPeer> {
        Box::pin(mcp_client::open_server_peer(
            Arc::new(PerfWireHost),
            server,
            startup,
            closed,
            owner,
        ))
    }
    fn discover<'a>(
        &'a self,
        server: McpServer,
        management: acp_config::McpServerManagement,
        existing_ids: &'a [&'a str],
        pool: Arc<McpSessionConnections>,
    ) -> HostFuture<'a, Vec<Arc<dyn Tool>>> {
        Box::pin(async move {
            Ok(discover_dynamic_mcp_tools::<McpPerfHost>(server, management, existing_ids, pool)
                .await?
                .tools
                .into_iter()
                .map(|tool| Arc::new(tool) as Arc<dyn Tool>)
                .collect())
        })
    }
    fn revoke_app(&self, _: &vw_api_transport::TenantScope, _: &str, _: &Path) {}
}

#[allow(unused_variables)]
impl ContextHost for McpPerfHost {
    type SessionSkillSources = ();
    type AsyncHooks = ();
    type EffectiveDefaults = agent_defaults::EffectiveDefaults;
    type PluginSessionSnapshot = ();
    type ToolDiscoverySession = crate::tool_search::ToolDiscoverySession;
    type ToolCatalogSnapshot = crate::catalog::ToolCatalogSnapshot;
    type ToolCatalog = crate::catalog::ToolCatalog;
    type InvokedSkillRecord = ();
    type ApprovalManager = agent_approval::ApprovalManager;
    type HookRunner = agent_hooks::HookRunner;
    type SecurityPolicy = agent_security::SecurityPolicy;
    type Observer = agent_observability::NoopObserver;
    type ImageAssetId = ();
    type ImageAssetScope = ();

    fn task_local() -> &'static tokio::task::LocalKey<Arc<ToolUseContext<Self>>> {
        &MCP_PERF_CONTEXT
    }
    fn current_tenant_scope() -> vw_api_transport::TenantScope {
        vw_api_transport::TenantScope::new("test-platform", "mcp-perf").unwrap()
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
        unreachable!()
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
        unreachable!()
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
        unreachable!()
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
        unreachable!()
    }
    async fn pre_hook(
        _: &Self::HookRunner,
        _: String,
        _: Value,
    ) -> tool_context::hooks::PreHookOutcome {
        unreachable!()
    }
    async fn post_hook<'a>(_: &'a Self::HookRunner, _: &'a str, _: &'a ToolResult, _: Duration) {}
}

impl McpToolHost for McpPerfHost {
    type Connections = McpSessionConnections;
    fn new_connections() -> Self::Connections {
        McpSessionConnections::new(Arc::new(PerfWireHost))
    }
    async fn load_config(_: Option<&Path>) -> anyhow::Result<acp_config::ResolvedAcpxConfig> {
        anyhow::bail!("unused")
    }
    fn connection_required(server: &McpServer) -> anyhow::Result<bool> {
        Ok(plugin_mcp::mcp_connection_settings::settings(server)?.required)
    }
    fn missing_executable(_: &McpServer) -> anyhow::Result<Option<(String, String)>> {
        Ok(None)
    }
    fn tool_allowed(server: &McpServer, name: &str) -> anyhow::Result<bool> {
        plugin_mcp::mcp_connection_settings::tool_allowed(server, name)
    }
    fn tool_binding(
        pool: &Self::Connections,
        server: &McpServer,
    ) -> Option<mcp_client::ToolCatalogBinding> {
        pool.tool_binding(server)
    }
    async fn with_client<T: Send, F>(_: &McpServer, _: Option<Duration>, _: F) -> anyhow::Result<T>
    where
        F: for<'a> FnOnce(&'a RunningMcpPeer) -> tool_mcp::ClientFuture<'a, T> + Send,
    {
        anyhow::bail!("unused")
    }
    async fn with_connection<T: Send, F>(
        pool: &Self::Connections,
        server: &McpServer,
        timeout: Option<Duration>,
        f: F,
    ) -> anyhow::Result<T>
    where
        F: for<'a> FnOnce(&'a RunningMcpPeer) -> tool_mcp::ClientFuture<'a, T> + Send,
    {
        pool.with_client(server, timeout, f).await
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

struct CountingExistingTool(AtomicUsize);

#[async_trait::async_trait]
impl Tool for CountingExistingTool {
    fn name(&self) -> &str {
        "existing"
    }
    fn description(&self) -> &str {
        "existing tool"
    }
    fn parameters_schema(&self) -> Value {
        json!({"type": "object"})
    }
    fn spec(&self) -> ToolSpec {
        self.0.fetch_add(1, Ordering::SeqCst);
        ToolSpec::new(self.name(), self.description(), self.parameters_schema())
    }
    async fn execute(&self, _: Value) -> anyhow::Result<ToolResult> {
        unreachable!()
    }
}

fn write_concurrent_mcp_script(dir: &Path) -> PathBuf {
    let script = dir.join("concurrent_mcp.py");
    std::fs::write(
        &script,
        r#"
import json
import os
import sys
import time

tool_name = sys.argv[1]
touch_path = sys.argv[2]
wait_path = sys.argv[3] if len(sys.argv) > 3 else ""

def send(payload):
    sys.stdout.write(json.dumps(payload, separators=(",", ":")) + "\n")
    sys.stdout.flush()

for line in sys.stdin:
    if not line.strip():
        continue
    message = json.loads(line)
    method = message.get("method")
    request_id = message.get("id")
    if method == "initialize":
        with open(touch_path, "w") as f:
            f.write("ready")
        if wait_path:
            deadline = time.time() + 3.0
            while not os.path.exists(wait_path):
                if time.time() >= deadline:
                    sys.exit(2)
                time.sleep(0.01)
            time.sleep(0.04)
        params = message.get("params") or {}
        send({
            "jsonrpc": "2.0",
            "id": request_id,
            "result": {
                "protocolVersion": params.get("protocolVersion", "2025-06-18"),
                "capabilities": {"tools": {"listChanged": False}},
                "serverInfo": {"name": tool_name, "version": "1.0.0"}
            }
        })
    elif method == "tools/list":
        send({
            "jsonrpc": "2.0",
            "id": request_id,
            "result": {
                "tools": [{
                    "name": tool_name,
                    "description": "Concurrent fixture tool",
                    "inputSchema": {"type": "object", "properties": {}}
                }]
            }
        })
    elif request_id is not None:
        send({"jsonrpc": "2.0", "id": request_id, "result": {}})
"#,
    )
    .expect("write concurrent mcp script");
    script
}

#[tokio::test]
async fn register_dynamic_mcp_tools_discovers_concurrently_and_merges_in_config_order() {
    let dir = tempfile::tempdir().expect("temp dir");
    let script = write_concurrent_mcp_script(dir.path());
    let python = std::env::var("PYTHON").unwrap_or_else(|_| "python3".to_string());
    let alpha_ready = dir.path().join("alpha.ready");
    let beta_ready = dir.path().join("beta.ready");

    // Server "alpha" (index 0) waits until server "beta" (index 1) has started, then finishes AFTER beta.
    // This fails unless both servers initialize concurrently, and verifies stable config-order merging.
    let alpha = McpServer::Stdio(McpServerStdio::new("alpha", python.clone()).args(vec![
        script.display().to_string(),
        "ping".to_string(),
        alpha_ready.display().to_string(),
        beta_ready.display().to_string(),
    ]));
    let beta = McpServer::Stdio(McpServerStdio::new("beta", python).args(vec![
        script.display().to_string(),
        "pong".to_string(),
        beta_ready.display().to_string(),
    ]));

    let mut config = acp_config::load_resolved_config_from_paths(
        dir.path().join("missing-global.json"),
        dir.path().join("missing-project.json"),
    )
    .await
    .expect("default resolved acpx config");
    config.mcp_servers = vec![alpha, beta];
    let existing = Arc::new(CountingExistingTool(AtomicUsize::new(0)));
    let mut tools: Vec<Arc<dyn Tool>> = vec![existing.clone()];
    let connections = Arc::new(<McpPerfHost as McpToolHost>::new_connections());

    register_dynamic_mcp_tools::<McpPerfHost>(&mut tools, Ok(config), Arc::clone(&connections))
        .await;

    assert_eq!(existing.0.load(Ordering::SeqCst), 1, "existing specs must be read only once");
    assert_eq!(tools.len(), 3, "both concurrent servers must register");
    assert_eq!(tools[0].name(), "existing");
    assert_eq!(tools[1].name(), tool_mcp::mcp_tool::mcp_tool_id("alpha", "ping").unwrap());
    assert_eq!(tools[2].name(), tool_mcp::mcp_tool::mcp_tool_id("beta", "pong").unwrap());
    connections.shutdown();
}

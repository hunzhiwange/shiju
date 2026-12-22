use crate::{Tool, ToolSpec, ToolCallResult, ToolCallError, ExecutedToolCall};
use crate::toolset::{boxed_registry_from_arcs, parse_tool_input, finish_tool_call, classify_message};
use crate::discovery::ToolDiscoveryCatalog;
use crate::tool_search::TOOL_SEARCH_ID;
use crate::agents::{agent_tool_parallel_limit, enabled_delegate_agents};
use agent_config::runtime_schema::Config;
use agent_security::SecurityPolicy;
use agent_runtime::NativeRuntime;
use runtime_types::RuntimeAdapter;
use plugin_mcp::mcp_connections::McpSessionConnections;
use tool_context::{context::ToolUseContext, host::ContextHost};
use std::{path::Path, sync::Arc};
use serde::{Serialize, Deserialize};
use serde_json::Value;
pub type SessionToolset = session_port::SessionToolset<tool_catalog::catalog::ToolCatalogSnapshot, McpSessionConnections>;
pub trait RuntimeHost: crate::factory::FactoryHost + ContextHost<SecurityPolicy = SecurityPolicy> {
 fn load_project_config(tenant: &vw_api_transport::TenantScope, workspace: &Path) -> impl std::future::Future<Output = anyhow::Result<Config>> + Send;
 fn mcp_connections(session: &str, root: &Path) -> Arc<McpSessionConnections>;
 fn discovery_state(discovery: &Self::ToolDiscoverySession) -> &tool_catalog::tool_search::ToolDiscoverySession;
 fn register_app(context: &ToolRuntimeContext<Self>, name: &str, result: &mut ToolCallResult) -> anyhow::Result<()>;
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(bound = "")]
pub struct ToolRuntimeContext<H: RuntimeHost> {
    pub session: String,
    pub root: Option<String>,
    #[serde(skip)]
    tool_use_context: Arc<ToolUseContext<H>>,
    #[serde(skip)]
    session_tools: SessionToolset,
    #[serde(skip)]
    file_delta_sink: Option<Arc<dyn Fn(tool_types::CommittedFileDelta) + Send + Sync>>,
    #[cfg(any(test, feature = "test-support"))]
    #[serde(skip)]
    test_config: Option<Arc<Config>>,
}

impl<H: RuntimeHost> Default for ToolRuntimeContext<H> {
    fn default() -> Self {
        Self::new(
            "default",
            std::env::current_dir().ok().map(|path| path.to_string_lossy().to_string()),
        )
    }
}

impl<H: RuntimeHost> ToolRuntimeContext<H> {
    pub fn new(session: impl Into<String>, root: Option<String>) -> Self {
        let session = session.into();
        let tool_use_context = ToolUseContext::new(session.clone(), root.clone());
        Self {
            session,
            root,
            tool_use_context: Arc::new(tool_use_context),
            session_tools: SessionToolset::default(),
            file_delta_sink: None,
            #[cfg(any(test, feature = "test-support"))]
            test_config: None,
        }
    }

    pub fn with_file_delta_sink(
        mut self,
        sink: impl Fn(tool_types::CommittedFileDelta) + Send + Sync + 'static,
    ) -> Self {
        self.file_delta_sink = Some(Arc::new(sink));
        self
    }

    fn delta_scope(&self) -> Option<tool_types::FileDeltaScope> {
        let sink = self.file_delta_sink.clone()?;
        Some(tool_types::FileDeltaScope::new(
            Path::new(self.root.as_deref()?),
            self.tool_use_context.tool_call_id()?,
            move |delta| sink(delta),
        ))
    }

    pub fn for_specs() -> Self {
        Self::new(
            "specs",
            std::env::current_dir().ok().map(|path| path.to_string_lossy().to_string()),
        )
    }

    pub fn with_tool_use_context(mut self, tool_use_context: ToolUseContext<H>) -> Self {
        self.tool_use_context = Arc::new(tool_use_context.with_root(self.root.clone()));
        self
    }

    pub fn tool_use_context(&self) -> Arc<ToolUseContext<H>> {
        self.tool_use_context.clone()
    }

    pub fn with_session_tools(mut self, session_tools: SessionToolset) -> Self {
        self.session_tools = session_tools;
        self
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn with_test_config(mut self, config: Config) -> Self {
        self.test_config = Some(Arc::new(config));
        self
    }

    pub fn path_security_policy(&self) -> Arc<SecurityPolicy> {
        let config = runtime_config_for_context(self);
        let base = self.tool_use_context();
        let workspace = base.workspace_root().unwrap_or_else(|| config.workspace_dir.clone());
        security_for_tool_context(&config, &workspace, &base)
    }

    pub fn session_tools(&self) -> &SessionToolset {
        &self.session_tools
    }
}

pub fn mcp_connections_for_context<H: RuntimeHost>(
    ctx: &ToolRuntimeContext<H>,
) -> Arc<McpSessionConnections> {
    ctx.session_tools.mcp_connections().unwrap_or_else(|| {
        let root = ctx
            .tool_use_context()
            .workspace_root()
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        H::mcp_connections(&ctx.session, &root)
    })
}





pub fn execution_tools_for_context<H: RuntimeHost>(ctx: &ToolRuntimeContext<H>) -> Vec<Box<dyn Tool>> {
    execution_environment_for_context(ctx).0
}

pub fn execution_environment_for_context<H: RuntimeHost>(
    ctx: &ToolRuntimeContext<H>,
) -> (Vec<Box<dyn Tool>>, Arc<ToolUseContext<H>>) {
    let config = runtime_config_for_context(ctx);
    execution_environment_for_config(ctx, config)
}

pub fn runtime_config_for_context<H: RuntimeHost>(ctx: &ToolRuntimeContext<H>) -> Arc<Config> {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(config) = &ctx.test_config {
        return config.clone();
    }
    let workspace_dir = ctx.tool_use_context().workspace_root().unwrap_or_else(|| {
        ctx.root.as_ref().map(std::path::PathBuf::from).unwrap_or_else(|| {
            std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
        })
    });

    H::block_on(async {
        match H::load_project_config(&ctx.tool_use_context().tenant_scope(), &workspace_dir).await {
            Ok(config) => Arc::new(config),
            Err(error) => {
                tracing::warn!(
                    "tool runtime: failed to load config, falling back to defaults: {error}"
                );
                let config = Config {
                    workspace_dir: workspace_dir.clone(),
                    config_path: workspace_dir.join(".vibewindow.json"),
                    ..Default::default()
                };
                Arc::new(config)
            }
        }
    })
}

pub fn agent_tool_parallel_limit_for_context<H: RuntimeHost>(
    ctx: &ToolRuntimeContext<H>,
    agent_name: &str,
) -> usize {
    let config = runtime_config_for_context(ctx);
    agent_tool_parallel_limit(&config.agents, agent_name)
}

pub fn execution_environment_for_config<H: RuntimeHost>(
    ctx: &ToolRuntimeContext<H>,
    config: Arc<Config>,
) -> (Vec<Box<dyn Tool>>, Arc<ToolUseContext<H>>) {
    tool_context::context::scope_tool_use_context_sync(ctx.tool_use_context().clone(), || {
        execution_environment_for_config_inner(ctx, config)
    })
}

pub fn execution_environment_for_config_inner<H: RuntimeHost>(
    ctx: &ToolRuntimeContext<H>,
    config: Arc<Config>,
) -> (Vec<Box<dyn Tool>>, Arc<ToolUseContext<H>>) {
    let base_context = ctx.tool_use_context();
    let workspace_dir = base_context.workspace_root().unwrap_or_else(|| {
        ctx.root.as_ref().map(std::path::PathBuf::from).unwrap_or_else(|| {
            std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
        })
    });
    let security = security_for_tool_context(&config, &workspace_dir, base_context.as_ref());
    let runtime: Arc<dyn RuntimeAdapter> = Arc::new(NativeRuntime::new());
    let browser_config = config.browser.clone();
    let http_config = config.http_request.clone();
    let web_fetch_config = config.web_fetch.clone();

    let tool_use_context = Arc::new(
        base_context.as_ref().clone().with_root(ctx.root.clone()).with_security(security.clone()),
    );

    let mut tools = crate::factory::all_tools_with_runtime::<H>(
        config.clone(),
        &security,
        runtime,
        &browser_config,
        &http_config,
        &web_fetch_config,
        &workspace_dir,
        &config.agents,
        None,
        config.as_ref(),
        Some(&ctx.session),
    );

    if !ctx.session_tools.is_empty() {
        let session_tool_names = ctx
            .session_tools
            .tools()
            .iter()
            .map(|tool| tool.name())
            .collect::<std::collections::HashSet<_>>();
        tools.retain(|tool| !session_tool_names.contains(tool.name()));
        let mut scoped_tools = boxed_registry_from_arcs(ctx.session_tools.tools().to_vec());
        scoped_tools.extend(tools);
        tools = scoped_tools;
    }

    tools.retain(|tool| tool.name() != TOOL_SEARCH_ID);
    if let Some(discovery) = tool_use_context.tool_discovery() {
        tools.retain(|tool| H::discovery_state(&discovery).authorizes(&tool.spec().id));
        if H::discovery_state(&discovery).authorizes(TOOL_SEARCH_ID) {
            tools.push(boxed_registry_from_arcs(vec![H::search_tool(&ToolDiscoveryCatalog::new(H::discovery_state(&discovery).authorized_specs()))]).remove(0));
        }
    } else {
        let catalog = ToolDiscoveryCatalog::new(tools.iter().map(|tool| tool.spec()).collect());
        if catalog.has_deferred_tools() {
            tools.push(boxed_registry_from_arcs(vec![H::search_tool(&catalog)]).remove(0));
        }
    }

    (tools, tool_use_context)
}

pub fn execution_environment_for_context_with_agent_callback<H: RuntimeHost>(
    ctx: &ToolRuntimeContext<H>,
    callback: tool_agents::agent_tool::AgentToolChildSessionCreatedCallback,
) -> (Vec<Box<dyn Tool>>, Arc<ToolUseContext<H>>) {
    let config = runtime_config_for_context(ctx);
    let (mut tools, tool_use_context) = execution_environment_for_config(ctx, config.clone());
    let delegate_agents = enabled_delegate_agents(&config.agents);
    if !delegate_agents.is_empty()
        && tool_use_context
            .tool_discovery()
            .is_none_or(|discovery| H::discovery_state(&discovery).authorizes("AgentTool"))
    {
        tools.retain(|tool| tool.name() != "AgentTool");
        let workspace_dir = tool_use_context.workspace_root().unwrap_or_else(|| {
            ctx.root.as_ref().map(std::path::PathBuf::from).unwrap_or_else(|| {
                std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
            })
        });
        tools.extend(boxed_registry_from_arcs(vec![H::agent_tool(delegate_agents, Some(ctx.session.clone()), workspace_dir, Some(callback))]));
    }
    (tools, tool_use_context)
}

use crate::security::security_for_tool_context;

pub fn tool_specs_for_context<H: RuntimeHost>(ctx: &ToolRuntimeContext<H>) -> Vec<ToolSpec> {
    if let Some(discovery) = ctx.tool_use_context().tool_discovery() {
        return H::discovery_state(&discovery).exposed_specs();
    }
    execution_environment_for_context(ctx).0.into_iter().map(|tool| tool.spec()).collect()
}

// The host may poll on a bridge thread. Bind inside the future, not around block_on.
fn execute_scoped<H: RuntimeHost>(
    ctx: &ToolRuntimeContext<H>,
    tools: &[Box<dyn Tool>],
    requested_name: &str,
    input: Value,
    context: Arc<ToolUseContext<H>>,
) -> Result<ExecutedToolCall, ToolCallError> {
    let call = Box::pin(execute_tool_from_registry(tools, requested_name, input, context));
    match ctx.delta_scope() {
        Some(scope) => H::block_on(scope.scope(call)),
        None => H::block_on(call),
    }
}

pub fn execute_tool_call<H: RuntimeHost>(
    requested_name: &str,
    input: &str,
    ctx: &ToolRuntimeContext<H>,
) -> Result<ToolCallResult, ToolCallError> {
    let parsed = parse_tool_input(requested_name, input)?;
    let (tools, tool_use_context) = execution_environment_for_context(ctx);
    let executed = execute_scoped(ctx, &tools, requested_name, parsed, tool_use_context.clone())?;
    let mut result = finish_tool_call(executed)?;
    if result.data.get("mcp_app").is_none() {
        return Ok(result);
    }
    let tools = tools.into_iter().map(Arc::from).collect();
    let mut app_context = ctx
        .clone()
        .with_tool_use_context((*tool_use_context).clone())
        .with_session_tools(SessionToolset::new(tools));
    app_context.file_delta_sink = None;
    H::register_app(&app_context, requested_name, &mut result)
        .map_err(|error| classify_message(error.to_string()))?;
    Ok(result)
}

pub fn execute_bound_app_tool<H: RuntimeHost>(
    requested_name: &str,
    input: &str,
    ctx: &ToolRuntimeContext<H>,
) -> Result<ToolCallResult, ToolCallError> {
    let parsed = parse_tool_input(requested_name, input)?;
    let (mut tools, tool_use_context) = execution_environment_for_context(ctx);
    tools.retain(|tool| tool.name() == requested_name);
    let executed =
        H::block_on(execute_tool_from_registry(&tools, requested_name, parsed, tool_use_context))?;
    finish_tool_call(executed)
}

pub fn execute_agent_tool_call<H: RuntimeHost>(
    requested_name: &str,
    input: &str,
    ctx: &ToolRuntimeContext<H>,
    callback: tool_agents::agent_tool::AgentToolChildSessionCreatedCallback,
) -> Result<ToolCallResult, ToolCallError> {
    let parsed = parse_tool_input(requested_name, input)?;
    let (tools, tool_use_context) =
        execution_environment_for_context_with_agent_callback(ctx, callback);
    let executed = execute_scoped(ctx, &tools, requested_name, parsed, tool_use_context.clone())?;
    finish_tool_call(executed)
}

pub async fn execute_tool_from_registry<H: RuntimeHost>(
    tools: &[Box<dyn Tool>],
    requested_name: &str,
    input: Value,
    tool_use_context: Arc<ToolUseContext<H>>,
) -> Result<ExecutedToolCall, ToolCallError> {
    tool_context::executor::execute_tool_from_registry(tools, requested_name, input, tool_use_context)
        .await
}


impl<H: RuntimeHost> std::fmt::Debug for ToolRuntimeContext<H> {
 fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
  f.debug_struct("ToolRuntimeContext").field("session", &self.session).field("root", &self.root).field("tool_use_context", &self.tool_use_context).field("session_tools", &self.session_tools).finish()
 }
}

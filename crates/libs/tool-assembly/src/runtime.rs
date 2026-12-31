use crate::agents::{agent_tool_parallel_limit, enabled_delegate_agents};
use crate::discovery::ToolDiscoveryCatalog;
use crate::tool_search::TOOL_SEARCH_ID;
use crate::toolset::{
    boxed_registry_from_arcs, classify_message, finish_tool_call, parse_tool_input,
};
use crate::{ExecutedToolCall, Tool, ToolCallError, ToolCallResult, ToolSpec};
use agent_config::runtime_schema::Config;
use agent_runtime::NativeRuntime;
use agent_security::SecurityPolicy;
use plugin_mcp::mcp_connections::McpSessionConnections;
use runtime_types::RuntimeAdapter;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{path::Path, sync::Arc};
use tool_context::{context::ToolUseContext, host::ContextHost};
pub type SessionToolset =
    session_port::SessionToolset<tool_catalog::catalog::ToolCatalogSnapshot, McpSessionConnections>;
pub trait RuntimeHost:
    crate::factory::FactoryHost + ContextHost<SecurityPolicy = SecurityPolicy>
{
    fn load_project_config(
        tenant: &vw_api_transport::TenantScope,
        workspace: &Path,
    ) -> impl std::future::Future<Output = anyhow::Result<Config>> + Send;
    fn mcp_connections(session: &str, root: &Path) -> Arc<McpSessionConnections>;
    fn discovery_state(
        discovery: &Self::ToolDiscoverySession,
    ) -> &tool_catalog::tool_search::ToolDiscoverySession;
    fn register_app(
        context: &ToolRuntimeContext<Self>,
        name: &str,
        result: &mut ToolCallResult,
    ) -> anyhow::Result<()>;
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

pub fn execution_tools_for_context<H: RuntimeHost>(
    ctx: &ToolRuntimeContext<H>,
) -> Vec<Box<dyn Tool>> {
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

pub(crate) fn known_spec_id_for_tool_name(name: &str) -> Option<&'static str> {
    match name {
        "shell" => Some("bash"),
        crate::ids::QUESTION_TOOL_ALIAS => Some(crate::ids::ASK_USER_QUESTION_TOOL_ID),
        crate::ids::TODO_READ_TOOL_ALIAS => Some(crate::ids::TODO_READ_TOOL_ID),
        crate::ids::TODO_WRITE_TOOL_ALIAS => Some(crate::ids::TODO_WRITE_TOOL_ID),
        crate::ids::WEB_FETCH_TOOL_ALIAS => Some(crate::ids::WEB_FETCH_TOOL_ID),
        crate::ids::WEB_SEARCH_TOOL_ALIAS => Some(crate::ids::WEB_SEARCH_TOOL_ID),
        crate::ids::BROWSER_TOOL_ALIAS => Some(crate::ids::BROWSER_TOOL_ID),
        crate::ids::BROWSER_OPEN_TOOL_ALIAS => Some(crate::ids::BROWSER_OPEN_TOOL_ID),
        _ => None,
    }
}

fn known_tool_matches_name(tool_name: &str, requested: &str) -> bool {
    if tool_name == requested || known_spec_id_for_tool_name(tool_name) == Some(requested) {
        return true;
    }
    match tool_name {
        "file_read" => requested == "read",
        "file_write" => requested == "write",
        "file_edit" | "edit" => requested == "file_edit" || requested == "edit",
        "web_fetch" => requested == "webfetch",
        "web_search_tool" => matches!(requested, "websearch" | "web_search"),
        "AgentTool" => matches!(requested, "Agent" | "agent_tool" | "agent"),
        "Config" => requested == "config",
        "Sleep" => requested == "sleep",
        "McpStatus" => requested == "mcp_status",
        _ => false,
    }
}

fn discovery_authorizes_tool(
    discovery: &tool_catalog::tool_search::ToolDiscoverySession,
    tool: &dyn Tool,
) -> bool {
    let name = tool.name();
    if discovery.authorizes(name) {
        return true;
    }
    known_spec_id_for_tool_name(name).is_some_and(|spec_id| discovery.authorizes(spec_id))
}

fn is_tool_search_request(requested_name: &str) -> bool {
    requested_name == TOOL_SEARCH_ID
        || requested_name.strip_prefix("functions.") == Some(TOOL_SEARCH_ID)
}

fn find_session_tool_index(tools: &[Arc<dyn Tool>], requested_name: &str) -> Option<usize> {
    let bare = requested_name.strip_prefix("functions.");
    for (index, tool) in tools.iter().enumerate() {
        let name = tool.name();
        if name == TOOL_SEARCH_ID {
            continue;
        }
        if known_tool_matches_name(name, requested_name) {
            return Some(index);
        }
        if let Some(bare_name) = bare
            && !name.starts_with("mcp__")
            && known_tool_matches_name(name, bare_name)
        {
            return Some(index);
        }
    }
    let matched = tool_types::find_registered_tool(tools, requested_name)?;
    tools.iter().position(|tool| tool.name() != TOOL_SEARCH_ID && Arc::ptr_eq(tool, matched))
}

fn tool_use_context_for_fast_path<H: RuntimeHost>(
    ctx: &ToolRuntimeContext<H>,
) -> Arc<ToolUseContext<H>> {
    let base_context = ctx.tool_use_context();
    if base_context.security().is_some()
        && base_context.root() == ctx.root.as_deref()
        && base_context.delegated_security().is_none()
    {
        return base_context;
    }
    let config = runtime_config_for_context(ctx);
    let workspace_dir = base_context.workspace_root().unwrap_or_else(|| {
        ctx.root.as_ref().map(std::path::PathBuf::from).unwrap_or_else(|| {
            std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
        })
    });
    let security = security_for_tool_context(&config, &workspace_dir, base_context.as_ref());
    Arc::new(base_context.as_ref().clone().with_root(ctx.root.clone()).with_security(security))
}

fn fast_path_tools_for_call<H: RuntimeHost>(
    ctx: &ToolRuntimeContext<H>,
    requested_name: &str,
) -> Option<(Vec<Box<dyn Tool>>, Arc<ToolUseContext<H>>)> {
    if is_tool_search_request(requested_name) {
        let discovery = ctx.tool_use_context().tool_discovery()?;
        let tool_use_context = tool_use_context_for_fast_path(ctx);
        let state = H::discovery_state(&discovery);
        let tools = if state.authorizes(TOOL_SEARCH_ID) {
            boxed_registry_from_arcs(vec![H::search_tool(&ToolDiscoveryCatalog::new(
                state.authorized_specs(),
            ))])
        } else {
            Vec::new()
        };
        return Some((tools, tool_use_context));
    }

    if ctx.session_tools.is_empty() {
        return None;
    }
    let session_tools = ctx.session_tools.tools();
    let matched_idx = find_session_tool_index(session_tools, requested_name)?;
    let matched = &session_tools[matched_idx];
    let tool_use_context = tool_use_context_for_fast_path(ctx);
    let discovery = tool_use_context.tool_discovery();

    if let Some(discovery) = discovery.as_ref()
        && !discovery_authorizes_tool(H::discovery_state(discovery), matched.as_ref())
    {
        return Some((Vec::new(), tool_use_context));
    }

    if tool_use_context.hook_runner().is_none() {
        return Some((boxed_registry_from_arcs(vec![Arc::clone(matched)]), tool_use_context));
    }

    let mut ordered = Vec::with_capacity(session_tools.len());
    ordered.push(Arc::clone(matched));
    for (idx, tool) in session_tools.iter().enumerate() {
        if idx == matched_idx || tool.name() == TOOL_SEARCH_ID {
            continue;
        }
        if discovery
            .as_ref()
            .is_some_and(|d| !discovery_authorizes_tool(H::discovery_state(d), tool.as_ref()))
        {
            continue;
        }
        ordered.push(Arc::clone(tool));
    }
    if let Some(discovery) = discovery.as_ref() {
        let state = H::discovery_state(discovery);
        if state.authorizes(TOOL_SEARCH_ID) {
            ordered.push(H::search_tool(&ToolDiscoveryCatalog::new(state.authorized_specs())));
        }
    }
    Some((boxed_registry_from_arcs(ordered), tool_use_context))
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

    let merged_session_tools = !ctx.session_tools.is_empty();
    if merged_session_tools {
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

    if let Some(discovery) = tool_use_context.tool_discovery() {
        let discovery_state = H::discovery_state(&discovery);
        tools.retain(|tool| {
            tool.name() != TOOL_SEARCH_ID
                && discovery_authorizes_tool(discovery_state, tool.as_ref())
        });
        if discovery_state.authorizes(TOOL_SEARCH_ID) {
            tools.push(
                boxed_registry_from_arcs(vec![H::search_tool(&ToolDiscoveryCatalog::new(
                    discovery_state.authorized_specs(),
                ))])
                .remove(0),
            );
        }
    } else if merged_session_tools {
        tools.retain(|tool| tool.name() != TOOL_SEARCH_ID);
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
        tools.extend(boxed_registry_from_arcs(vec![H::agent_tool(
            delegate_agents,
            Some(ctx.session.clone()),
            workspace_dir,
            Some(callback),
        )]));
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
    let (tools, tool_use_context, used_session_fast_path) =
        if let Some((tools, tool_use_context)) = fast_path_tools_for_call(ctx, requested_name) {
            (tools, tool_use_context, !ctx.session_tools.is_empty())
        } else {
            let (tools, tool_use_context) = execution_environment_for_context(ctx);
            (tools, tool_use_context, false)
        };
    let executed = execute_scoped(ctx, &tools, requested_name, parsed, tool_use_context.clone())?;
    let mut result = finish_tool_call(executed)?;
    if result.data.get("mcp_app").is_none() {
        return Ok(result);
    }
    let session_tools = if used_session_fast_path {
        ctx.session_tools.clone()
    } else {
        SessionToolset::new(tools.into_iter().map(Arc::from).collect())
    };
    let mut app_context = ctx
        .clone()
        .with_tool_use_context((*tool_use_context).clone())
        .with_session_tools(session_tools);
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
    if !ctx.session_tools.is_empty()
        && requested_name != TOOL_SEARCH_ID
        && let Some(tool) =
            ctx.session_tools.tools().iter().find(|tool| tool.name() == requested_name)
    {
        let tool_use_context = tool_use_context_for_fast_path(ctx);
        let authorized = tool_use_context.tool_discovery().is_none_or(|discovery| {
            discovery_authorizes_tool(H::discovery_state(&discovery), tool.as_ref())
        });
        let tools =
            if authorized { boxed_registry_from_arcs(vec![Arc::clone(tool)]) } else { Vec::new() };
        let executed = H::block_on(execute_tool_from_registry(
            &tools,
            requested_name,
            parsed,
            tool_use_context,
        ))?;
        return finish_tool_call(executed);
    }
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
    tool_context::executor::execute_tool_from_registry(
        tools,
        requested_name,
        input,
        tool_use_context,
    )
    .await
}

impl<H: RuntimeHost> std::fmt::Debug for ToolRuntimeContext<H> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolRuntimeContext")
            .field("session", &self.session)
            .field("root", &self.root)
            .field("tool_use_context", &self.tool_use_context)
            .field("session_tools", &self.session_tools)
            .finish()
    }
}

#[cfg(test)]
#[path = "runtime_perf_tests.rs"]
mod runtime_perf_tests;

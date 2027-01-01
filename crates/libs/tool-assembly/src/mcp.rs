use anyhow::Context;
use plugin_mcp::mcp_connections::McpSessionConnections;
use std::{
    collections::BTreeSet,
    future::Future,
    pin::Pin,
    sync::Arc,
    task::{Context as TaskContext, Poll},
};
use tool_mcp::McpToolHost;
use tool_types::Tool;

struct JoinAllOrdered<Fut: Future> {
    futures: Vec<Pin<Box<Fut>>>,
    outputs: Vec<Option<Fut::Output>>,
    pending: usize,
}

impl<Fut: Future> JoinAllOrdered<Fut> {
    fn new(futures: Vec<Fut>) -> Self {
        let pending = futures.len();
        let outputs = (0..pending).map(|_| None).collect();
        let futures = futures.into_iter().map(Box::pin).collect();
        Self { futures, outputs, pending }
    }
}

impl<Fut: Future> Unpin for JoinAllOrdered<Fut> {}

impl<Fut: Future> Future for JoinAllOrdered<Fut> {
    type Output = Vec<Fut::Output>;

    fn poll(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        for idx in 0..this.futures.len() {
            if this.outputs[idx].is_some() {
                continue;
            }
            if let Poll::Ready(output) = this.futures[idx].as_mut().poll(cx) {
                this.outputs[idx] = Some(output);
                this.pending -= 1;
            }
        }
        if this.pending == 0 {
            let outputs = this
                .outputs
                .iter_mut()
                .map(|slot| slot.take().expect("completed future output"))
                .collect();
            Poll::Ready(outputs)
        } else {
            Poll::Pending
        }
    }
}

pub async fn register_dynamic_mcp_tools<H: McpToolHost<Connections = McpSessionConnections>>(
    tool_arcs: &mut Vec<Arc<dyn Tool>>,
    config: anyhow::Result<acp_config::ResolvedAcpxConfig>,
    connections: Arc<McpSessionConnections>,
) {
    let config = match config {
        Ok(config) => config,
        Err(error) => {
            let _ = connections.synchronize(&[]);
            tracing::warn!("MCP toolset: failed to load ACP config for dynamic tools: {error}");
            return;
        }
    };

    let enabled = config
        .mcp_servers
        .iter()
        .filter(|server| mcp_client::management_for_server(&config, server).enabled)
        .cloned()
        .collect::<Vec<_>>();
    if connections.synchronize(&enabled).is_err() {
        connections.record_required_failure("configuration");
        return;
    }

    let mut enabled_entries = Vec::new();
    for server in &config.mcp_servers {
        let server_label = mcp_client::server_name(server).to_string();
        let management = mcp_client::management_for_server(&config, server);
        if !management.enabled {
            tracing::debug!(
                server = server_label.as_str(),
                "MCP toolset: skipped disabled MCP server"
            );
            continue;
        }
        enabled_entries.push((server.clone(), server_label, management));
    }

    if enabled_entries.is_empty() {
        return;
    }

    let base_reserved_ids =
        Arc::new(tool_arcs.iter().map(|tool| tool.spec().id).collect::<BTreeSet<_>>());
    let discovery_futures = enabled_entries
        .iter()
        .map(|(server, _, management)| {
            discover_with_reserved_ids::<H>(
                server.clone(),
                management.clone(),
                Arc::clone(&base_reserved_ids),
                Arc::clone(&connections),
            )
        })
        .collect::<Vec<_>>();
    let results = JoinAllOrdered::new(discovery_futures).await;

    let mut has_resources_or_prompts = false;
    let mut merged_ids = (*base_reserved_ids).clone();
    for ((server, server_label, management), result) in enabled_entries.into_iter().zip(results) {
        let result = result.and_then(|discovered| {
            for tool in &discovered.tools {
                if merged_ids.contains(tool.name()) {
                    anyhow::bail!("MCP tool id '{}' collides with an existing tool", tool.name());
                }
            }
            Ok(discovered)
        });
        match result {
            Ok(discovered) => {
                connections.register_tool_source(server, management);
                has_resources_or_prompts |= discovered.has_resources_or_prompts;
                for tool in discovered.tools {
                    tracing::debug!(
                        server = server_label.as_str(),
                        tool_id = tool.name(),
                        "MCP toolset: registered dynamic tool"
                    );
                    merged_ids.insert(tool.name().to_owned());
                    tool_arcs.push(Arc::new(tool));
                }
            }
            Err(error) => {
                if management.required
                    || plugin_mcp::mcp_connection_settings::settings(&server)
                        .is_ok_and(|settings| settings.required)
                {
                    connections.record_required_failure(&server_label);
                    tracing::error!(
                        server = server_label.as_str(),
                        "MCP toolset: required server failed dynamic tool discovery: {error}"
                    );
                } else {
                    tracing::warn!(
                        server = server_label.as_str(),
                        "MCP toolset: failed to discover dynamic tools: {error}"
                    );
                }
            }
        }
    }
    if has_resources_or_prompts {
        tool_arcs
            .push(Arc::new(tool_mcp::mcp_resource::McpResourceTool::<H>::new(config, connections)));
    }
}

pub struct DiscoveredMcpTools<H: McpToolHost> {
    pub tools: Vec<tool_mcp::mcp_tool::McpTool<H>>,
    pub has_resources_or_prompts: bool,
}

pub async fn discover_dynamic_mcp_tools<H: McpToolHost<Connections = McpSessionConnections>>(
    server: agent_client_protocol::McpServer,
    management: acp_config::McpServerManagement,
    existing_tool_ids: &[&str],
    connections: Arc<McpSessionConnections>,
) -> anyhow::Result<DiscoveredMcpTools<H>> {
    let reserved_ids = existing_tool_ids.iter().map(|id| (*id).to_owned()).collect();
    discover_with_reserved_ids::<H>(server, management, Arc::new(reserved_ids), connections).await
}

async fn discover_with_reserved_ids<H: McpToolHost<Connections = McpSessionConnections>>(
    server: agent_client_protocol::McpServer,
    management: acp_config::McpServerManagement,
    reserved_ids: Arc<BTreeSet<String>>,
    connections: Arc<McpSessionConnections>,
) -> anyhow::Result<DiscoveredMcpTools<H>> {
    let server_label = mcp_client::server_name(&server).to_string();
    let configured_server = server.clone();

    let timeout = mcp_client::management_timeout(&management);

    let tool_connections = connections.clone();
    connections
        .with_client_context(&server, timeout, move |client, settings, initial_tools| {
            Box::pin(async move {
                let peer = client.peer();
                let has_resources_or_prompts = peer.peer_info().is_some_and(|info| {
                    info.capabilities.resources.is_some() || info.capabilities.prompts.is_some()
                });
                if peer.peer_info().is_some_and(|info| info.capabilities.tools.is_none()) {
                    return Ok(DiscoveredMcpTools { tools: Vec::new(), has_resources_or_prompts });
                }
                let tools = match initial_tools {
                    Some(tools) => tools,
                    None => client
                        .service()
                        .catalogs
                        .tools(peer)
                        .await
                        .context("failed to list MCP tools")?,
                };
                let server_instructions =
                    peer.peer_info().and_then(|info| info.instructions.as_deref());
                let mut allowed_tools = Vec::new();
                for tool in tools.iter() {
                    let tool_id =
                        tool_mcp::mcp_tool::mcp_tool_id(&server_label, tool.name.as_ref())?;
                    if mcp_client::mcp_tool_allowed(&management, tool.name.as_ref(), &tool_id)
                        && settings.tool_allowed(tool.name.as_ref())
                    {
                        allowed_tools.push(tool.clone());
                    }
                }
                let mut specs = tool_mcp::mcp_tool::mcp_tools_to_specs_with_reserved_ids(
                    &server_label,
                    server_instructions,
                    &allowed_tools,
                    reserved_ids.as_ref(),
                )?;

                if settings.supports_parallel_tool_calls == Some(false) {
                    for spec in &mut specs {
                        spec.concurrency_safe = false;
                    }
                }
                let tools = allowed_tools
                    .into_iter()
                    .zip(specs)
                    .map(|(tool, spec)| {
                        tool_mcp::mcp_tool::McpTool::<H>::from_session_server(
                            configured_server.clone(),
                            tool.name.to_string(),
                            spec,
                            tool_connections.clone(),
                            timeout,
                        )
                    })
                    .collect();
                Ok(DiscoveredMcpTools { tools, has_resources_or_prompts })
            })
        })
        .await
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "mcp_perf_tests.rs"]
mod mcp_perf_tests;

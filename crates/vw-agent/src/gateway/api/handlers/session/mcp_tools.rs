use std::{path::Path, sync::Arc};

use axum::{
    Json,
    extract::{Extension, Query, State},
};
use config_agent_profile::{AgentDefault, AgentRuntime};
use vw_api_tools::{SessionMcpTool, SessionMcpToolsQuery, ToolSource};
use vw_api_transport::TenantScope;

use crate::gateway::{ApiError, AppState};
use crate::tools::{Tool, ToolUseContext, context::AgentContextHost};

pub(super) async fn list(
    State(state): State<AppState>,
    Extension(tenant): Extension<TenantScope>,
    Query(query): Query<SessionMcpToolsQuery>,
) -> Result<Json<Vec<SessionMcpTool>>, ApiError> {
    let workspace = state.config.lock().workspace_dir.clone();
    let workspace = super::super::mcp_host::inspection_workspace(
        &tenant,
        &workspace,
        query.directory.as_deref(),
    )
    .await
    .map_err(|error| ApiError::bad_request(error.to_string()))?;
    let directory = workspace.to_string_lossy().into_owned();
    super::shared::with_tenant_instance(tenant.clone(), directory.clone(), move || {
        Box::pin(async move {
            discover(tenant, directory, query)
                .await
                .map(Json)
                .map_err(|_| ApiError::bad_request("Unable to load session MCP tools"))
        })
    })
    .await
}

async fn discover(
    tenant: TenantScope,
    directory: String,
    query: SessionMcpToolsQuery,
) -> anyhow::Result<Vec<SessionMcpTool>> {
    let workspace = Path::new(&directory);
    let config = crate::config::get_project_for_tenant(&tenant, workspace).await?;
    let mut agents = config_agent::merged_agent_configs(&config.agents);
    let project = crate::project::instance::project()
        .ok_or_else(|| anyhow::anyhow!("MCP discovery requires a project"))?;
    let binding = match query.session_id.as_deref() {
        Some(id) if !crate::session::fork_execution::is_selectable(&project.id, id).await? => {
            crate::session::agent_binding::load_scoped(&project.id, id).await?
        }
        _ => None,
    };
    let agent = match binding {
        Some(binding) => {
            let mut definition = agents.remove(&binding.agent).unwrap_or_default();
            binding.apply(&mut definition);
            definition
        }
        None => agents
            .remove(&query.agent)
            .filter(|agent| agent.enabled)
            .ok_or_else(|| anyhow::anyhow!("Unknown or disabled agent"))?,
    };
    if !matches!(agent.runtime, AgentRuntime::Native) {
        return Ok(Vec::new());
    }

    let session = query.session_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let mut context = ToolUseContext::new(session.clone(), Some(directory.clone()));
    if let AgentDefault::Fixed(servers) = agent.defaults.mcp {
        context = context.with_native_mcp_selection(servers.into_iter().collect());
    }
    crate::tools::scope_tool_use_context(Arc::new(context), async {
        let config =
            crate::tools::mcp_common::load_resolved_runtime_mcp_config_from(workspace).await?;
        // Use the session's credential scope with an independent pool so a preview
        // cannot refresh or retire connections in an active model turn.
        let connections = Arc::new(crate::plugins::McpSessionConnections::for_form_owner(
            crate::plugins::compat::mcp_connections::catalog_host(),
            mcp_client::FormOwner { session, tenant },
        ));
        let mut tools: Vec<Arc<dyn Tool>> = Vec::new();
        tool_assembly::mcp::register_dynamic_mcp_tools::<AgentContextHost>(
            &mut tools,
            Ok(config),
            connections.clone(),
        )
        .await;
        connections.shutdown();

        let exact_mcp_tools = agent
            .allowed_tools
            .iter()
            .filter(|id| config_tools::is_mcp_dynamic_tool_id(id))
            .collect::<std::collections::HashSet<_>>();
        let mut items = tools
            .into_iter()
            .map(|tool| tool.spec())
            .filter(|spec| {
                spec.source == ToolSource::Mcp
                    && (spec.exposure.is_direct() || spec.exposure.is_deferred())
                    && (exact_mcp_tools.is_empty() || exact_mcp_tools.contains(&spec.id))
            })
            .map(|spec| SessionMcpTool {
                id: spec.id,
                display_name: spec.display_name,
                description: spec.description,
            })
            .collect::<Vec<_>>();
        items.sort_unstable_by(|a, b| a.id.cmp(&b.id));
        Ok(items)
    })
    .await
}

#[cfg(test)]
#[path = "mcp_tools_tests.rs"]
mod tests;

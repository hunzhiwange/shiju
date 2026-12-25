use std::path::{Path, PathBuf};
use vw_api_transport::TenantScope;

pub(super) async fn inspection_workspace(
    tenant: &TenantScope,
    workspace: &Path,
    directory: Option<&str>,
) -> anyhow::Result<PathBuf> {
    let requested = directory.filter(|directory| !directory.trim().is_empty()).map(Path::new);
    let Some(requested) = requested.filter(|requested| *requested != workspace) else {
        return Ok(workspace.to_owned());
    };
    let projects = crate::project::list(tenant).await?;
    anyhow::ensure!(
        projects.iter().any(|project| {
            Path::new(&project.worktree) == requested
                || project.sandboxes.iter().any(|path| Path::new(path) == requested)
        }),
        "MCP inspection directory is not registered in this tenant"
    );
    Ok(requested.to_owned())
}

pub(super) struct Host;
impl gateway_mcp::server::host::McpHost for Host {
    async fn inspect(
        workspace: &std::path::Path,
        directory: Option<&str>,
        server: Option<&str>,
    ) -> anyhow::Result<vw_api_mcp_inspect::McpInspectResponse> {
        use crate::tools::mcp_inspect;
        let workspace = inspection_workspace(&Self::current_tenant(), workspace, directory).await?;
        let mut response = if let Some(name) = server {
            let mut config =
                crate::tools::mcp_common::load_resolved_acp_config_from(&workspace).await?;
            config.mcp_servers.retain(|server| mcp_client::server_name(server) == name);
            mcp_inspect::inspect_mcp_servers(&config).await
        } else {
            mcp_inspect::inspect_mcp_servers_from_workspace(&workspace).await?
        };
        let workspace_directory = workspace.to_string_lossy();
        for server in &mut response.servers {
            server.workspace_directory = Some(workspace_directory.to_string());
        }
        Ok(response)
    }
    fn current_tenant() -> vw_api_transport::TenantScope {
        crate::session::ui_store::current_tenant_scope()
    }
    fn call(
        tenant: vw_api_transport::TenantScope,
        session: &str,
        server: &str,
        binding: &str,
        name: &str,
        arguments: serde_json::Value,
    ) -> anyhow::Result<serde_json::Value> {
        crate::session::ui_store::with_tenant_scope_sync(tenant, || {
            crate::plugins::mcp_app_execution::call(session, server, binding, name, arguments)
        })
    }
}

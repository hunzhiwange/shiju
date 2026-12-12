use super::{GatewayClient, WorkspaceMemoryError, WorkspaceMemoryScope};
use vw_api_workspace_memory::{WorkspaceDirectory};

impl GatewayClient {
    pub async fn open_workspace_directory(
        &self, scope: &WorkspaceMemoryScope, subdir: WorkspaceDirectory, token: &str,
    ) -> Result<(), WorkspaceMemoryError> {
        gateway_workspace_memory::GatewayWorkspaceMemoryClient::new(self.transport.clone())
            .open_workspace_directory(scope, subdir, token).await
    }
}

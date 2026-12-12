use super::{GatewayWorkspaceMemoryClient, WorkspaceMemoryError, WorkspaceMemoryScope};
use vw_api_workspace_memory::{WorkspaceDirectory, WorkspaceOpenDirectoryRequest};

impl GatewayWorkspaceMemoryClient {
    pub async fn open_workspace_directory(
        &self, scope: &WorkspaceMemoryScope, subdir: WorkspaceDirectory, token: &str,
    ) -> Result<(), WorkspaceMemoryError> {
        let body = serde_json::to_value(WorkspaceOpenDirectoryRequest { subdir })
            .map_err(|_| WorkspaceMemoryError::InvalidInput)?;
        self.workspace_request(reqwest::Method::POST, "open-directory", scope, token, Some(body)).await?;
        Ok(())
    }
}

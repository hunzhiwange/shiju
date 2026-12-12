use super::GatewayClient;
pub use gateway_project_profile::project_profile_api::*;
use vw_api_project_profiles::*;

impl GatewayClient {
    pub async fn project_profile_list(&self, scope: &ProjectProfileApiScope) -> Result<Vec<ProjectProfile>, ProjectProfileApiError> {
        gateway_project_profile::GatewayProjectProfileClient::new(self.transport.clone())
            .project_profile_list(scope).await
    }

    pub async fn project_profile_current(&self, scope: &ProjectProfileApiScope) -> Result<ProjectProfileCurrent, ProjectProfileApiError> {
        gateway_project_profile::GatewayProjectProfileClient::new(self.transport.clone())
            .project_profile_current(scope).await
    }

    pub async fn project_profile_create(&self, scope: &ProjectProfileApiScope, name: &str) -> Result<ProjectProfile, ProjectProfileApiError> {
        gateway_project_profile::GatewayProjectProfileClient::new(self.transport.clone())
            .project_profile_create(scope, name).await
    }

    pub async fn project_profile_rename(&self, scope: &ProjectProfileApiScope, id: &ProjectProfileId, expected_version: u64, name: &str) -> Result<ProjectProfile, ProjectProfileApiError> {
        gateway_project_profile::GatewayProjectProfileClient::new(self.transport.clone())
            .project_profile_rename(scope, id, expected_version, name).await
    }

    pub async fn project_profile_resnapshot(&self, scope: &ProjectProfileApiScope, id: &ProjectProfileId, expected_version: u64) -> Result<ProjectProfile, ProjectProfileApiError> {
        gateway_project_profile::GatewayProjectProfileClient::new(self.transport.clone())
            .project_profile_resnapshot(scope, id, expected_version).await
    }

    pub async fn project_profile_delete(&self, scope: &ProjectProfileApiScope, id: &ProjectProfileId, expected_version: u64) -> Result<ProjectProfileDeleted, ProjectProfileApiError> {
        gateway_project_profile::GatewayProjectProfileClient::new(self.transport.clone())
            .project_profile_delete(scope, id, expected_version).await
    }

    pub async fn project_profile_clear(&self, scope: &ProjectProfileApiScope) -> Result<ProjectProfileCurrent, ProjectProfileApiError> {
        gateway_project_profile::GatewayProjectProfileClient::new(self.transport.clone())
            .project_profile_clear(scope).await
    }

    pub async fn project_profile_preview(
        &self, scope: &ProjectProfileApiScope, id: &ProjectProfileId, expected_version: u64,
    ) -> Result<serde_json::Value, ProjectProfileApiError> {
        gateway_project_profile::GatewayProjectProfileClient::new(self.transport.clone())
            .project_profile_preview(scope, id, expected_version).await
    }

    pub async fn project_profile_apply(
        &self, scope: &ProjectProfileApiScope, id: &ProjectProfileId, expected_version: u64,
    ) -> Result<serde_json::Value, ProjectProfileApiError> {
        gateway_project_profile::GatewayProjectProfileClient::new(self.transport.clone())
            .project_profile_apply(scope, id, expected_version).await
    }

    pub async fn project_profile_result(
        &self, scope: &ProjectProfileApiScope,
    ) -> Result<ProjectProfileStoredResult, ProjectProfileApiError> {
        gateway_project_profile::GatewayProjectProfileClient::new(self.transport.clone())
            .project_profile_result(scope).await
    }

    pub async fn project_profile_progress(
        &self, scope: &ProjectProfileApiScope, operation_id: &str,
    ) -> Result<serde_json::Value, ProjectProfileApiError> {
        gateway_project_profile::GatewayProjectProfileClient::new(self.transport.clone())
            .project_profile_progress(scope, operation_id).await
    }

    pub async fn project_profile_cancel(
        &self, scope: &ProjectProfileApiScope, operation_id: &str,
    ) -> Result<serde_json::Value, ProjectProfileApiError> {
        gateway_project_profile::GatewayProjectProfileClient::new(self.transport.clone())
            .project_profile_cancel(scope, operation_id).await
    }

}

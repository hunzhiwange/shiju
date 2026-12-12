use super::{AgentAppsSettingsError, GatewayClient};
use gateway_app_diagnostics::GatewayAppDiagnosticsClient;
use {
    vw_api_transport::TaskId,
    vw_api_app_diagnostics::DiagnosticEndpointCandidatesQuery,
    vw_api_app_diagnostics::DiagnosticEndpointCandidatesResponse,
    vw_api_app_diagnostics::DiagnosticJobIdentity,
    vw_api_app_diagnostics::DiagnosticJobSnapshot,
    vw_api_app_diagnostics::DiagnosticScopeQuery,
    vw_api_app_diagnostics::DiagnosticStartRequest,
};

impl GatewayClient {
    pub async fn diagnostic_endpoint_candidates(
        &self,
        scope: &DiagnosticScopeQuery,
        query: &DiagnosticEndpointCandidatesQuery,
        token: &str,
    ) -> Result<DiagnosticEndpointCandidatesResponse, AgentAppsSettingsError> {
        GatewayAppDiagnosticsClient::new(self.transport.clone())
            .diagnostic_endpoint_candidates(scope, query, token).await
    }

    pub async fn diagnostic_start(
        &self,
        scope: &DiagnosticScopeQuery,
        request: &DiagnosticStartRequest,
        token: &str,
    ) -> Result<DiagnosticJobIdentity, AgentAppsSettingsError> {
        GatewayAppDiagnosticsClient::new(self.transport.clone())
            .diagnostic_start(scope, request, token).await
    }

    pub async fn diagnostic_status(
        &self,
        scope: &DiagnosticScopeQuery,
        task_id: &TaskId,
        token: &str,
    ) -> Result<DiagnosticJobSnapshot, AgentAppsSettingsError> {
        GatewayAppDiagnosticsClient::new(self.transport.clone())
            .diagnostic_status(scope, task_id, token).await
    }

    pub async fn diagnostic_cancel(
        &self,
        scope: &DiagnosticScopeQuery,
        task_id: &TaskId,
        token: &str,
    ) -> Result<DiagnosticJobSnapshot, AgentAppsSettingsError> {
        GatewayAppDiagnosticsClient::new(self.transport.clone())
            .diagnostic_cancel(scope, task_id, token).await
    }
}

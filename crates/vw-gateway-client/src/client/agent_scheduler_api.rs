use vw_api_agent_scheduler::{
    AgentSchedulerTaskReleaseCatalog, AgentSchedulerTaskReleaseMutation,
    AgentSchedulerTaskLabelDto, AgentSchedulerTaskLabelMutation,
    AgentSchedulerTaskModuleDto, AgentSchedulerTaskModuleMutation, AgentSchedulerTaskPropertyDto,
    AgentSchedulerTaskPropertyMutation,
    AgentSchedulerBulkCommandRequest, AgentSchedulerBulkCommandResponse,
    AgentSchedulerCommandRequest, AgentSchedulerCommandResponse, AgentSchedulerCreateTaskRequest,
    AgentSchedulerCreateTaskResponse, AgentSchedulerLegacyImportRequest,
    AgentSchedulerLegacyImportResponse, AgentSchedulerOutboxDrainRequest,
    AgentSchedulerOutboxDrainResponse, AgentSchedulerReplaceTaskGraphRequest,
    AgentSchedulerScopeDto, AgentSchedulerTaskArtifactsResponse,
    AgentSchedulerTaskBoardEventsResponse, AgentSchedulerTaskBoardStatusResponse,
    AgentSchedulerTaskBoardWorkflowResponse, AgentSchedulerTaskGraphResponse,
    AgentSchedulerTaskLogsResponse, AgentSchedulerTaskMetadataUpdateRequest,
    AgentSchedulerTaskMetadataUpdateResponse, AgentSchedulerWakeRequest,
    AgentSchedulerWakeResponse,
};

use super::GatewayClient;

impl GatewayClient {
    pub async fn agent_scheduler_create_task(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerCreateTaskRequest,
    ) -> Result<AgentSchedulerCreateTaskResponse, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone()).agent_scheduler_create_task(scope, request).await
    }

    pub async fn agent_scheduler_command(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerCommandRequest,
    ) -> Result<AgentSchedulerCommandResponse, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone()).agent_scheduler_command(scope, request).await
    }

    pub async fn agent_scheduler_bulk_command(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerBulkCommandRequest,
    ) -> Result<AgentSchedulerBulkCommandResponse, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone()).agent_scheduler_bulk_command(scope, request).await
    }

    pub async fn agent_scheduler_status(
        &self,
        scope: &AgentSchedulerScopeDto,
    ) -> Result<AgentSchedulerTaskBoardStatusResponse, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone()).agent_scheduler_status(scope).await
    }

    pub async fn agent_scheduler_task_graph(
        &self,
        scope: &AgentSchedulerScopeDto,
    ) -> Result<AgentSchedulerTaskGraphResponse, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone()).agent_scheduler_task_graph(scope).await
    }

    pub async fn agent_scheduler_replace_task_graph(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerReplaceTaskGraphRequest,
    ) -> Result<AgentSchedulerTaskGraphResponse, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone()).agent_scheduler_replace_task_graph(scope, request).await
    }

    pub async fn agent_scheduler_workflow(
        &self,
        scope: &AgentSchedulerScopeDto,
    ) -> Result<AgentSchedulerTaskBoardWorkflowResponse, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone()).agent_scheduler_workflow(scope).await
    }

    pub async fn agent_scheduler_task_labels(
        &self,
        scope: &AgentSchedulerScopeDto,
    ) -> Result<Vec<AgentSchedulerTaskLabelDto>, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone())
            .agent_scheduler_task_labels(scope).await
    }

    pub async fn agent_scheduler_mutate_task_labels(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerTaskLabelMutation,
    ) -> Result<Vec<AgentSchedulerTaskLabelDto>, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone())
            .agent_scheduler_mutate_task_labels(scope, request).await
    }

    pub async fn agent_scheduler_task_modules(
        &self,
        scope: &AgentSchedulerScopeDto,
    ) -> Result<Vec<AgentSchedulerTaskModuleDto>, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone())
            .agent_scheduler_task_modules(scope).await
    }

    pub async fn agent_scheduler_mutate_task_modules(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerTaskModuleMutation,
    ) -> Result<Vec<AgentSchedulerTaskModuleDto>, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone())
            .agent_scheduler_mutate_task_modules(scope, request).await
    }

    pub async fn agent_scheduler_task_releases(
        &self,
        scope: &AgentSchedulerScopeDto,
    ) -> Result<AgentSchedulerTaskReleaseCatalog, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone())
            .agent_scheduler_task_releases(scope).await
    }

    pub async fn agent_scheduler_mutate_task_releases(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerTaskReleaseMutation,
    ) -> Result<AgentSchedulerTaskReleaseCatalog, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone())
            .agent_scheduler_mutate_task_releases(scope, request).await
    }

    pub async fn agent_scheduler_task_properties(
        &self,
        scope: &AgentSchedulerScopeDto,
    ) -> Result<Vec<AgentSchedulerTaskPropertyDto>, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone())
            .agent_scheduler_task_properties(scope).await
    }

    pub async fn agent_scheduler_mutate_task_properties(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerTaskPropertyMutation,
    ) -> Result<Vec<AgentSchedulerTaskPropertyDto>, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone())
            .agent_scheduler_mutate_task_properties(scope, request).await
    }


    pub async fn agent_scheduler_update_task_metadata(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
        request: &AgentSchedulerTaskMetadataUpdateRequest,
    ) -> Result<AgentSchedulerTaskMetadataUpdateResponse, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone()).agent_scheduler_update_task_metadata(scope, task_id, request).await
    }

    pub async fn agent_scheduler_import_legacy_tasks(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerLegacyImportRequest,
    ) -> Result<AgentSchedulerLegacyImportResponse, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone()).agent_scheduler_import_legacy_tasks(scope, request).await
    }

    pub async fn agent_scheduler_logs(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
    ) -> Result<AgentSchedulerTaskLogsResponse, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone()).agent_scheduler_logs(scope, task_id).await
    }

    pub async fn agent_scheduler_artifacts(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
    ) -> Result<AgentSchedulerTaskArtifactsResponse, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone()).agent_scheduler_artifacts(scope, task_id).await
    }

    pub async fn agent_scheduler_events(
        &self,
        scope: &AgentSchedulerScopeDto,
        after_cursor: Option<i64>,
    ) -> Result<AgentSchedulerTaskBoardEventsResponse, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone()).agent_scheduler_events(scope, after_cursor).await
    }

    pub fn agent_scheduler_events_stream_path(
        scope: &AgentSchedulerScopeDto,
        after_cursor: Option<i64>,
    ) -> String {
        gateway_scheduler::GatewaySchedulerClient::agent_scheduler_events_stream_path(scope, after_cursor)
    }

    pub async fn agent_scheduler_wake(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerWakeRequest,
    ) -> Result<AgentSchedulerWakeResponse, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone()).agent_scheduler_wake(scope, request).await
    }

    pub async fn agent_scheduler_drain_outbox(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerOutboxDrainRequest,
    ) -> Result<AgentSchedulerOutboxDrainResponse, String> {
        gateway_scheduler::GatewaySchedulerClient::new(self.transport().clone()).agent_scheduler_drain_outbox(scope, request).await
    }
}

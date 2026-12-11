//! 既有调度服务注入契约。

use anyhow::Result;
use async_trait::async_trait;
use gateway_types::ApiError;
use task_scheduler_core::domain::AgentSchedulerContext;
use vw_api_agent_scheduler::{
    AgentSchedulerCopyTaskRequest, AgentSchedulerCopyTaskResponse,
    AgentSchedulerSubtaskBatchRequest, AgentSchedulerSubtaskBatchResponse,
    AgentSchedulerTaskAttachmentDto, AgentSchedulerTaskDetailChange, AgentSchedulerTaskDetailDto,
    AgentSchedulerWorkLogsQuery, AgentSchedulerWorkLogsResponse,
};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskLabelDto, AgentSchedulerTaskLabelMutation,
    AgentSchedulerTaskReleaseCatalog, AgentSchedulerTaskReleaseMutation,
    AgentSchedulerTaskModuleDto, AgentSchedulerTaskModuleMutation, AgentSchedulerTaskPropertyDto,
    AgentSchedulerTaskPropertyMutation,
};
use vw_api_agent_scheduler::{
    AgentSchedulerBulkCommandRequest,
    AgentSchedulerBulkCommandResponse,
    AgentSchedulerCreateTaskRequest,
    AgentSchedulerCreateTaskResponse,
    AgentSchedulerTaskCreationTreeRequest, AgentSchedulerTaskCreationTreeResponse,
    AgentSchedulerLegacyImportRequest,
    AgentSchedulerLegacyImportResponse,
    AgentSchedulerReplaceTaskGraphRequest,
    AgentSchedulerTaskArtifactsResponse,
    AgentSchedulerTaskBoardEventsResponse,
    AgentSchedulerTaskBoardStatusResponse,
    AgentSchedulerTaskBoardWorkflowResponse,
    AgentSchedulerSelectWorkflowRequest,
    AgentSchedulerUpdateWorkflowHandoffRequest,
    AgentSchedulerTaskGraphResponse,
    AgentSchedulerTaskLogsResponse,
    AgentSchedulerTaskBoardTaskDto,
    AgentSchedulerTaskMetadataUpdateRequest,
    AgentSchedulerTaskMetadataUpdateResponse,
};
use vw_api_agent_scheduler::{
    AgentSchedulerCommandRequest as AgentSchedulerProjectCommandRequest,
    AgentSchedulerCommandResponse as AgentSchedulerProjectCommandResponse,
    AgentSchedulerWakeRequest as AgentSchedulerProjectWakeRequest,
    AgentSchedulerWakeResponse as AgentSchedulerProjectWakeResponse,
    AgentSchedulerOutboxDrainRequest as AgentSchedulerProjectOutboxDrainRequest,
    AgentSchedulerOutboxDrainResponse as AgentSchedulerProjectOutboxDrainResponse,
};
use crate::types::*;

/// The host supplies the project agent catalog, packaged skill and chat runtime.
#[async_trait]
pub trait TaskCreationDraftRuntime: Send + Sync {
    async fn agent(
        &self,
        context: &AgentSchedulerContext,
        agent_id: &str,
    ) -> Result<TaskCreationDraftAgent, ApiError>;

    fn bundled_plan_skill(&self) -> Result<&'static str, ApiError>;

    async fn complete(
        &self,
        context: AgentSchedulerContext,
        request: vw_api_chat::chat::GatewayChatStreamRequest,
        cancellation: tokio_util::sync::CancellationToken,
    ) -> Result<String, ApiError>;
}

pub enum TaskCreationDraftAgent {
    Native,
    Acp {
        capabilities: Vec<vw_api_acp_model::acp_model_source::AcpModelSourceCapability>,
        force_model_selection: bool,
    },
}

#[async_trait]
pub trait AgentSchedulerGateway: Send + Sync {
    async fn create_task(
        &self,
        request: AgentSchedulerCreateTaskRequest,
    ) -> Result<AgentSchedulerCreateTaskResponse, ApiError>;

    async fn create_task_scoped(
        &self,
        _context: AgentSchedulerContext,
        request: AgentSchedulerCreateTaskRequest,
    ) -> Result<AgentSchedulerCreateTaskResponse, ApiError> {
        self.create_task(request).await
    }

    async fn create_task_tree_scoped(
        &self,
        _context: AgentSchedulerContext,
        _request: AgentSchedulerTaskCreationTreeRequest,
    ) -> Result<AgentSchedulerTaskCreationTreeResponse, ApiError> {
        Err(ApiError::internal("agent scheduler task tree gateway is not configured"))
    }

    async fn list_tasks(
        &self,
        query: AgentSchedulerTasksQuery,
    ) -> Result<AgentSchedulerTasksResponse, ApiError>;

    async fn wake(
        &self,
        _request: AgentSchedulerWakeRequest,
    ) -> Result<AgentSchedulerWakeResponse, ApiError> {
        Err(ApiError::internal("agent scheduler wake gateway is not configured"))
    }

    async fn recover(
        &self,
        _request: AgentSchedulerRecoveryRequest,
    ) -> Result<AgentSchedulerRecoveryResponse, ApiError> {
        Err(ApiError::internal("agent scheduler recovery gateway is not configured"))
    }

    async fn list_events(
        &self,
        query: AgentSchedulerEventsQuery,
    ) -> Result<AgentSchedulerEventsResponse, ApiError>;

    async fn drain_outbox(
        &self,
        request: AgentSchedulerOutboxDrainRequest,
    ) -> Result<AgentSchedulerOutboxDrainResponse, ApiError>;

    async fn command(
        &self,
        _project_id: String,
        _project_path: AgentSchedulerContext,
        _request: AgentSchedulerProjectCommandRequest,
    ) -> Result<AgentSchedulerProjectCommandResponse, ApiError> {
        Err(ApiError::internal("agent scheduler command gateway is not configured"))
    }

    async fn bulk_command(
        &self,
        _project_id: String,
        _project_path: AgentSchedulerContext,
        _request: AgentSchedulerBulkCommandRequest,
    ) -> Result<AgentSchedulerBulkCommandResponse, ApiError> {
        Err(ApiError::internal("agent scheduler bulk command gateway is not configured"))
    }

    async fn task_board_workflow(
        &self,
        _project_id: String,
        _project_path: AgentSchedulerContext,
    ) -> Result<AgentSchedulerTaskBoardWorkflowResponse, ApiError> {
        Err(ApiError::internal("agent scheduler task board workflow gateway is not configured"))
    }

    async fn select_task_board_workflow(
        &self,
        _project_id: String,
        _context: AgentSchedulerContext,
        _request: AgentSchedulerSelectWorkflowRequest,
    ) -> Result<AgentSchedulerTaskBoardWorkflowResponse, ApiError> {
        Err(ApiError::not_implemented("agent scheduler workflow selection is not configured"))
    }

    async fn update_task_board_workflow_handoff(
        &self,
        _project_id: String,
        _context: AgentSchedulerContext,
        _request: AgentSchedulerUpdateWorkflowHandoffRequest,
    ) -> Result<AgentSchedulerTaskBoardWorkflowResponse, ApiError> {
        Err(ApiError::not_implemented("agent scheduler project handoff editing is not configured"))
    }

    async fn task_labels(
        &self,
        _context: AgentSchedulerContext,
    ) -> Result<Vec<AgentSchedulerTaskLabelDto>, ApiError> {
        Err(ApiError::not_implemented("agent scheduler task labels are not configured"))
    }

    async fn mutate_task_labels(
        &self,
        _context: AgentSchedulerContext,
        _request: AgentSchedulerTaskLabelMutation,
    ) -> Result<Vec<AgentSchedulerTaskLabelDto>, ApiError> {
        Err(ApiError::not_implemented("agent scheduler task labels are not configured"))
    }

    async fn task_modules(
        &self,
        _context: AgentSchedulerContext,
    ) -> Result<Vec<AgentSchedulerTaskModuleDto>, ApiError> {
        Err(ApiError::not_implemented("agent scheduler task modules are not configured"))
    }

    async fn mutate_task_modules(
        &self,
        _context: AgentSchedulerContext,
        _request: AgentSchedulerTaskModuleMutation,
    ) -> Result<Vec<AgentSchedulerTaskModuleDto>, ApiError> {
        Err(ApiError::not_implemented("agent scheduler task modules are not configured"))
    }

    async fn task_releases(
        &self,
        _context: AgentSchedulerContext,
    ) -> Result<AgentSchedulerTaskReleaseCatalog, ApiError> {
        Err(ApiError::not_implemented("agent scheduler task releases are not configured"))
    }

    async fn mutate_task_releases(
        &self,
        _context: AgentSchedulerContext,
        _request: AgentSchedulerTaskReleaseMutation,
    ) -> Result<AgentSchedulerTaskReleaseCatalog, ApiError> {
        Err(ApiError::not_implemented("agent scheduler task releases are not configured"))
    }

    async fn task_properties(
        &self,
        _context: AgentSchedulerContext,
    ) -> Result<Vec<AgentSchedulerTaskPropertyDto>, ApiError> {
        Err(ApiError::not_implemented("agent scheduler task properties are not configured"))
    }

    async fn mutate_task_properties(
        &self,
        _context: AgentSchedulerContext,
        _request: AgentSchedulerTaskPropertyMutation,
    ) -> Result<Vec<AgentSchedulerTaskPropertyDto>, ApiError> {
        Err(ApiError::not_implemented("agent scheduler task properties are not configured"))
    }

    async fn project_progress_history(
        &self,
        _context: AgentSchedulerContext,
        _utc_offset_minutes: i16,
    ) -> Result<vw_api_agent_scheduler::AgentSchedulerProjectProgressHistory, ApiError> {
        Err(ApiError::not_implemented("agent scheduler progress history is not configured"))
    }

    async fn project_activity(
        &self,
        _context: AgentSchedulerContext,
        _before: Option<vw_api_agent_scheduler::AgentSchedulerProjectActivityCursor>,
        _limit: usize,
    ) -> Result<vw_api_agent_scheduler::AgentSchedulerProjectActivityPage, ApiError> {
        Err(ApiError::not_implemented("agent scheduler project activity is not configured"))
    }

    async fn task_board_status(
        &self,
        _project_id: String,
        _project_path: AgentSchedulerContext,
    ) -> Result<AgentSchedulerTaskBoardStatusResponse, ApiError> {
        Err(ApiError::internal("agent scheduler task board gateway is not configured"))
    }

    async fn task_graph(
        &self,
        _project_id: String,
        _project_path: AgentSchedulerContext,
    ) -> Result<AgentSchedulerTaskGraphResponse, ApiError> {
        Err(ApiError::internal("agent scheduler task graph gateway is not configured"))
    }

    async fn replace_task_graph(
        &self,
        _project_id: String,
        _project_path: AgentSchedulerContext,
        _request: AgentSchedulerReplaceTaskGraphRequest,
    ) -> Result<AgentSchedulerTaskGraphResponse, ApiError> {
        Err(ApiError::internal("agent scheduler task graph gateway is not configured"))
    }



    async fn update_task_metadata(
        &self,
        _project_id: String,
        _project_path: AgentSchedulerContext,
        _task_id: String,
        _request: AgentSchedulerTaskMetadataUpdateRequest,
    ) -> Result<AgentSchedulerTaskMetadataUpdateResponse, ApiError> {
        Err(ApiError::internal("agent scheduler task board metadata gateway is not configured"))
    }

    async fn work_logs(
        &self,
        _context: AgentSchedulerContext,
        _query: AgentSchedulerWorkLogsQuery,
    ) -> Result<AgentSchedulerWorkLogsResponse, ApiError> {
        Err(ApiError::internal("agent scheduler work log gateway is not configured"))
    }

    async fn task_detail(
        &self,
        _context: AgentSchedulerContext,
        _task_id: String,
    ) -> Result<AgentSchedulerTaskDetailDto, ApiError> {
        Err(ApiError::internal("agent scheduler task detail gateway is not configured"))
    }

    async fn can_read_task_session(
        &self,
        _context: &AgentSchedulerContext,
        _task_id: String,
        _session_id: &str,
    ) -> Result<bool, ApiError> {
        Ok(false)
    }

    async fn reply_target(
        &self,
        _context: AgentSchedulerContext,
        _task_id: String,
        _agent: Option<String>,
    ) -> Result<vw_api_agent_scheduler::AgentSchedulerTaskReplyTarget, ApiError> {
        Err(ApiError::internal("agent scheduler reply target gateway is not configured"))
    }

    async fn change_task_detail(
        &self,
        _context: AgentSchedulerContext,
        _task_id: String,
        _change: AgentSchedulerTaskDetailChange,
    ) -> Result<AgentSchedulerTaskDetailDto, ApiError> {
        Err(ApiError::internal("agent scheduler task detail gateway is not configured"))
    }

    async fn change_subtasks(
        &self,
        _context: AgentSchedulerContext,
        _parent_id: String,
        _request: AgentSchedulerSubtaskBatchRequest,
    ) -> Result<AgentSchedulerSubtaskBatchResponse, ApiError> {
        Err(ApiError::internal("agent scheduler subtask editing is not configured"))
    }

    async fn copy_task(
        &self,
        _context: AgentSchedulerContext,
        _task_id: String,
        _request: AgentSchedulerCopyTaskRequest,
    ) -> Result<AgentSchedulerCopyTaskResponse, ApiError> {
        Err(ApiError::internal("agent scheduler task copying is not configured"))
    }

    async fn upload_task_attachment(
        &self,
        _context: AgentSchedulerContext,
        _task_id: String,
        _name: String,
        _content: axum::body::Bytes,
    ) -> Result<AgentSchedulerTaskAttachmentDto, ApiError> {
        Err(ApiError::internal("agent scheduler task attachment gateway is not configured"))
    }

    async fn download_task_attachment(
        &self,
        _context: AgentSchedulerContext,
        _task_id: String,
        _attachment_id: String,
    ) -> Result<Vec<u8>, ApiError> {
        Err(ApiError::internal("agent scheduler task attachment gateway is not configured"))
    }

    async fn import_legacy_tasks(
        &self,
        _project_id: String,
        _project_path: AgentSchedulerContext,
        _request: AgentSchedulerLegacyImportRequest,
    ) -> Result<AgentSchedulerLegacyImportResponse, ApiError> {
        Err(ApiError::internal("agent scheduler legacy import gateway is not configured"))
    }

    async fn task_logs(
        &self,
        _project_path: AgentSchedulerContext,
        _task_id: String,
    ) -> Result<AgentSchedulerTaskLogsResponse, ApiError> {
        Err(ApiError::internal("agent scheduler log gateway is not configured"))
    }

    async fn task_artifacts(
        &self,
        _project_path: AgentSchedulerContext,
        _task_id: String,
    ) -> Result<AgentSchedulerTaskArtifactsResponse, ApiError> {
        Err(ApiError::internal("agent scheduler artifact gateway is not configured"))
    }

    async fn task_board_events(
        &self,
        _project_id: String,
        _project_path: AgentSchedulerContext,
        _query: AgentSchedulerProjectEventsQuery,
    ) -> Result<AgentSchedulerTaskBoardEventsResponse, ApiError> {
        Err(ApiError::internal("agent scheduler event gateway is not configured"))
    }

    async fn wake_project(
        &self,
        _project_id: String,
        _project_path: AgentSchedulerContext,
        _request: AgentSchedulerProjectWakeRequest,
    ) -> Result<AgentSchedulerProjectWakeResponse, ApiError> {
        Err(ApiError::internal("agent scheduler project wake gateway is not configured"))
    }

    async fn drain_project_outbox(
        &self,
        _project_path: AgentSchedulerContext,
        _request: AgentSchedulerProjectOutboxDrainRequest,
    ) -> Result<AgentSchedulerProjectOutboxDrainResponse, ApiError> {
        Err(ApiError::internal("agent scheduler project outbox gateway is not configured"))
    }
}

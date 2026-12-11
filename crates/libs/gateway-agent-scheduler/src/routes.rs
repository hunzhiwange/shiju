//! 项目作用域调度路由。

use anyhow::Result;
use gateway_types::ApiError;
use task_scheduler_core::domain::AgentSchedulerContext;
use vw_api_agent_scheduler::{
    AgentSchedulerCopyTaskRequest, AgentSchedulerCopyTaskResponse,
    AgentSchedulerSubtaskBatchRequest, AgentSchedulerSubtaskBatchResponse,
    AgentSchedulerTaskAttachmentDto, AgentSchedulerTaskDetailChange, AgentSchedulerTaskDetailDto,
    AgentSchedulerWorkLogsQuery, AgentSchedulerWorkLogsResponse, MAX_TASK_ATTACHMENT_BYTES,
};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskLabelDto, AgentSchedulerTaskLabelMutation,
    AgentSchedulerTaskReleaseCatalog, AgentSchedulerTaskReleaseMutation,
    AgentSchedulerTaskModuleDto, AgentSchedulerTaskModuleMutation, AgentSchedulerTaskPropertyDto,
    AgentSchedulerTaskPropertyMutation,
};
use vw_api_agent_scheduler::AgentSchedulerOutboxDrainResponse as AgentSchedulerProjectOutboxDrainResponse;
use vw_api_agent_scheduler::{
    AgentSchedulerBulkCommandRequest,
    AgentSchedulerBulkCommandResponse,
    AgentSchedulerCreateTaskRequest,
    AgentSchedulerCreateTaskResponse,
    AgentSchedulerTaskCreationTreeRequest, AgentSchedulerTaskCreationTreeResponse,
    AgentSchedulerLegacyImportRequest,
    AgentSchedulerLegacyImportResponse,
    AgentSchedulerReplaceTaskGraphRequest,
    AgentSchedulerScope,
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
    AgentSchedulerWorkProjectSnapshotDto,
};
use vw_api_agent_scheduler::{
    AgentSchedulerCommandRequest as AgentSchedulerProjectCommandRequest,
    AgentSchedulerCommandResponse as AgentSchedulerProjectCommandResponse,
    AgentSchedulerWakeRequest as AgentSchedulerProjectWakeRequest,
    AgentSchedulerWakeResponse as AgentSchedulerProjectWakeResponse,
    AgentSchedulerOutboxDrainRequest as AgentSchedulerProjectOutboxDrainRequest,
};
use crate::types::*;
use std::convert::Infallible;
use std::sync::Arc;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Extension, Path as AxumPath, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response, Sse, sse::{Event, KeepAlive}};
use axum::routing::{patch, post};
use axum::{Json, Router};
use futures_util::{StreamExt, stream};
use vw_api_transport::id::{ProjectId, ProjectScope, TenantScope};
use agent_project as project;
use crate::{AgentSchedulerGateway, TaskCreationDraftRuntime};
use vw_api_agent_scheduler::{AgentSchedulerTaskCreationDraft, AgentSchedulerTaskCreationDraftRequest};

type SharedAgentSchedulerGateway = Arc<dyn AgentSchedulerGateway>;

pub fn router_with_gateway<S>(gateway: SharedAgentSchedulerGateway) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{


    Router::new()
        .route(
            "/agent-scheduler/tasks",
            axum::routing::get(agent_scheduler_work_tasks),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/commands",
            post(agent_scheduler_project_command),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/commands/bulk",
            post(agent_scheduler_project_bulk_command),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/workflow",
            axum::routing::get(agent_scheduler_project_workflow)
                .put(agent_scheduler_project_select_workflow)
                .patch(agent_scheduler_project_update_workflow_handoff),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/labels",
            axum::routing::get(agent_scheduler_project_labels)
                .post(agent_scheduler_project_mutate_labels),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/modules",
            axum::routing::get(agent_scheduler_project_modules)
                .post(agent_scheduler_project_mutate_modules),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/releases",
            axum::routing::get(agent_scheduler_project_releases)
                .post(agent_scheduler_project_mutate_releases),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/properties",
            axum::routing::get(agent_scheduler_project_properties)
                .post(agent_scheduler_project_mutate_properties),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/tasks",
            axum::routing::get(agent_scheduler_project_tasks)
                .post(agent_scheduler_project_create_task),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/tasks/draft",
            post(agent_scheduler_project_create_task_draft).layer(DefaultBodyLimit::max(256 * 1024)),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/tasks/tree",
            post(agent_scheduler_project_create_task_tree).layer(DefaultBodyLimit::max(256 * 1024)),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/progress",
            axum::routing::get(agent_scheduler_project_progress),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/activity",
            axum::routing::get(agent_scheduler_project_activity),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/task-graph",
            axum::routing::get(agent_scheduler_project_task_graph)
                .put(agent_scheduler_project_replace_task_graph),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/tasks/{task_id}/metadata",
            patch(agent_scheduler_project_update_task_metadata),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/tasks/{task_id}/reply-target",
            axum::routing::get(agent_scheduler_project_reply_target),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/tasks/{task_id}/detail",
            axum::routing::get(agent_scheduler_project_task_detail)
                .patch(agent_scheduler_project_change_task_detail),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/tasks/{task_id}/sessions/{session_id}/stream",
            axum::routing::get(agent_scheduler_project_task_session_stream),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/work-logs",
            axum::routing::get(agent_scheduler_project_work_logs),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/tasks/{task_id}/children",
            patch(change_subtasks),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/tasks/{task_id}/attachments",
            post(upload_task_attachment).layer(DefaultBodyLimit::max(MAX_TASK_ATTACHMENT_BYTES)),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/tasks/{task_id}/attachments/{attachment_id}",
            axum::routing::get(download_task_attachment),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/legacy-import",
            post(agent_scheduler_project_legacy_import),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/tasks/{task_id}/logs",
            axum::routing::get(agent_scheduler_project_logs),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/tasks/{task_id}/artifacts",
            axum::routing::get(agent_scheduler_project_artifacts),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/events",
            axum::routing::get(agent_scheduler_project_events),
        )
        .route(
            "/agent-scheduler/projects/{project_id}/events/stream",
            axum::routing::get(agent_scheduler_project_events_stream),
        )
        .route("/agent-scheduler/projects/{project_id}/wake", post(agent_scheduler_project_wake))
        .route(
            "/agent-scheduler/projects/{project_id}/outbox/drain",
            post(agent_scheduler_project_drain_outbox),
        )
        .layer(Extension(gateway))
}

/// The host mounts this route with middleware that authenticates the user in TenantScope.
pub fn task_copy_router<S: Clone + Send + Sync + 'static>(
    gateway: SharedAgentSchedulerGateway,
) -> Router<S> {
    Router::new()
        .route(
            "/agent-scheduler/projects/{project_id}/tasks/{task_id}/copy",
            post(agent_scheduler_project_copy_task),
        )
        .layer(Extension(gateway))
}

async fn agent_scheduler_project_command(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerProjectCommandRequest>,
) -> Result<Json<AgentSchedulerProjectCommandResponse>, ApiError> {
    let project_path = resolve_project_context(tenant, &project_id).await?;
    gateway.command(project_id, project_path, body).await.map(Json)
}

async fn agent_scheduler_project_bulk_command(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerBulkCommandRequest>,
) -> Result<Json<AgentSchedulerBulkCommandResponse>, ApiError> {
    let project_path = resolve_project_context(tenant, &project_id).await?;
    gateway.bulk_command(project_id, project_path, body).await.map(Json)
}

async fn agent_scheduler_project_workflow(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
) -> Result<Json<AgentSchedulerTaskBoardWorkflowResponse>, ApiError> {
    let project_path = resolve_project_context(tenant, &project_id).await?;
    gateway.task_board_workflow(project_id, project_path).await.map(Json)
}

async fn agent_scheduler_project_select_workflow(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerSelectWorkflowRequest>,
) -> Result<Json<AgentSchedulerTaskBoardWorkflowResponse>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.select_task_board_workflow(project_id, context, body).await.map(Json)
}

async fn agent_scheduler_project_update_workflow_handoff(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerUpdateWorkflowHandoffRequest>,
) -> Result<Json<AgentSchedulerTaskBoardWorkflowResponse>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.update_task_board_workflow_handoff(project_id, context, body).await.map(Json)
}

async fn agent_scheduler_project_labels(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
) -> Result<Json<Vec<AgentSchedulerTaskLabelDto>>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.task_labels(context).await.map(Json)
}

async fn agent_scheduler_project_mutate_labels(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerTaskLabelMutation>,
) -> Result<Json<Vec<AgentSchedulerTaskLabelDto>>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.mutate_task_labels(context, body).await.map(Json)
}

async fn agent_scheduler_project_modules(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
) -> Result<Json<Vec<AgentSchedulerTaskModuleDto>>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.task_modules(context).await.map(Json)
}

async fn agent_scheduler_project_mutate_modules(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerTaskModuleMutation>,
) -> Result<Json<Vec<AgentSchedulerTaskModuleDto>>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.mutate_task_modules(context, body).await.map(Json)
}

async fn agent_scheduler_project_releases(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
) -> Result<Json<AgentSchedulerTaskReleaseCatalog>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.task_releases(context).await.map(Json)
}

async fn agent_scheduler_project_mutate_releases(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerTaskReleaseMutation>,
) -> Result<Json<AgentSchedulerTaskReleaseCatalog>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.mutate_task_releases(context, body).await.map(Json)
}

async fn agent_scheduler_project_properties(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
) -> Result<Json<Vec<AgentSchedulerTaskPropertyDto>>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.task_properties(context).await.map(Json)
}

async fn agent_scheduler_project_mutate_properties(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerTaskPropertyMutation>,
) -> Result<Json<Vec<AgentSchedulerTaskPropertyDto>>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.mutate_task_properties(context, body).await.map(Json)
}

async fn agent_scheduler_project_tasks(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
) -> Result<Json<AgentSchedulerTaskBoardStatusResponse>, ApiError> {
    let project_path = resolve_project_context(tenant, &project_id).await?;
    gateway.task_board_status(project_id, project_path).await.map(Json)
}

#[derive(serde::Deserialize)]
struct ProjectProgressQuery {
    #[serde(default)]
    utc_offset_minutes: i16,
}

async fn agent_scheduler_project_progress(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Query(query): Query<ProjectProgressQuery>,
) -> Result<Json<vw_api_agent_scheduler::AgentSchedulerProjectProgressHistory>, ApiError> {
    if !(-14 * 60..=14 * 60).contains(&query.utc_offset_minutes) {
        return Err(ApiError::bad_request("invalid UTC offset"));
    }
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.project_progress_history(context, query.utc_offset_minutes).await.map(Json)
}

#[derive(serde::Deserialize)]
struct ProjectActivityQuery {
    before: Option<String>,
    limit: Option<usize>,
}

async fn agent_scheduler_project_activity(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Query(query): Query<ProjectActivityQuery>,
) -> Result<Json<vw_api_agent_scheduler::AgentSchedulerProjectActivityPage>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    let before = query.before.as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(|_| ApiError::bad_request("invalid project activity cursor"))?;
    gateway.project_activity(context, before, query.limit.unwrap_or(30)).await.map(Json)
}

#[derive(serde::Deserialize)]
struct WorkTasksQuery {
    exclude_project_id: Option<ProjectId>,
}

async fn agent_scheduler_work_tasks(
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Query(query): Query<WorkTasksQuery>,
) -> Result<Json<Vec<AgentSchedulerWorkProjectSnapshotDto>>, ApiError> {
    let projects = project::accessible_projects(&tenant)
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;
    let projects = projects.into_iter().filter(|project| {
        !project.worktree.trim().is_empty()
            && query.exclude_project_id.as_ref().map(|id| id.as_ref()) != Some(project.id.as_str())
    });
    let snapshots = stream::iter(projects)
        .map(|project| {
            let tenant = tenant.clone();
            let gateway = gateway.clone();
            async move {
                let project_id = ProjectId::from(project.id);
                let directory = project.worktree;
                let snapshot = async {
                    let scope = ProjectScope::new(tenant, project_id.clone())
                        .map_err(|error| ApiError::bad_request(error.to_string()))?;
                    let context = AgentSchedulerContext::new(AgentSchedulerScope::new(scope), directory.as_str())
                        .map_err(|error| ApiError::internal(error.to_string()))?;
                    gateway.task_board_status(project_id.as_ref().to_owned(), context).await
                }
                .await;
                if snapshot.is_err() {
                    tracing::warn!(project_id = %project_id.as_ref(), "work task snapshot unavailable");
                }
                AgentSchedulerWorkProjectSnapshotDto {
                    project_id,
                    directory,
                    name: project.name,
                    snapshot: snapshot.ok(),
                }
            }
        })
        .buffered(4)
        .collect()
        .await;
    Ok(Json(snapshots))
}

async fn agent_scheduler_project_create_task_draft(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    runtime: Option<Extension<Arc<dyn TaskCreationDraftRuntime>>>,
    Json(body): Json<AgentSchedulerTaskCreationDraftRequest>,
) -> Result<Json<AgentSchedulerTaskCreationDraft>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    let Extension(runtime) =
        runtime.ok_or_else(|| ApiError::internal("task draft runtime is unavailable"))?;
    crate::task_creation_draft::generate(runtime.as_ref(), context, body)
        .await
        .map(Json)
}

async fn agent_scheduler_project_create_task_tree(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerTaskCreationTreeRequest>,
) -> Result<Json<AgentSchedulerTaskCreationTreeResponse>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.create_task_tree_scoped(context, body).await.map(Json)
}

pub async fn agent_scheduler_project_create_task(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerCreateTaskRequest>,
) -> Result<Json<AgentSchedulerCreateTaskResponse>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.create_task_scoped(context, body).await.map(Json)
}

pub async fn agent_scheduler_project_task_graph(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
) -> Result<Json<AgentSchedulerTaskGraphResponse>, ApiError> {
    let project_path = resolve_project_context(tenant, &project_id).await?;
    gateway.task_graph(project_id, project_path).await.map(Json)
}

pub async fn agent_scheduler_project_replace_task_graph(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerReplaceTaskGraphRequest>,
) -> Result<Json<AgentSchedulerTaskGraphResponse>, ApiError> {
    let project_path = resolve_project_context(tenant, &project_id).await?;
    gateway.replace_task_graph(project_id, project_path, body).await.map(Json)
}



async fn agent_scheduler_project_update_task_metadata(
    AxumPath((project_id, task_id)): AxumPath<(String, String)>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerTaskMetadataUpdateRequest>,
) -> Result<Json<AgentSchedulerTaskMetadataUpdateResponse>, ApiError> {
    let project_path = resolve_project_context(tenant, &project_id).await?;
    gateway.update_task_metadata(project_id, project_path, task_id, body).await.map(Json)
}

async fn agent_scheduler_project_work_logs(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Query(query): Query<AgentSchedulerWorkLogsQuery>,
) -> Result<Json<AgentSchedulerWorkLogsResponse>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.work_logs(context, query).await.map(Json)
}

async fn agent_scheduler_project_task_detail(
    AxumPath((project_id, task_id)): AxumPath<(String, String)>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
) -> Result<Json<AgentSchedulerTaskDetailDto>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.task_detail(context, task_id).await.map(Json)
}

#[derive(serde::Deserialize)]
struct TaskSessionStreamQuery {
    assistant_id: Option<String>,
    after: Option<u64>,
}

async fn agent_scheduler_project_task_session_stream(
    AxumPath((project_id, task_id, session_id)): AxumPath<(String, String, String)>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Query(query): Query<TaskSessionStreamQuery>,
) -> Result<Response, ApiError> {
    use gateway_resumable_stream::{global_stream_store, sse_response};

    let context = resolve_project_context(tenant.clone(), &project_id).await?;
    if !gateway.can_read_task_session(&context, task_id, &session_id).await? {
        return Err(ApiError::not_found("task execution session not found"));
    }
    let resume = query.assistant_id.as_deref().zip(query.after);
    Ok(global_stream_store()
        .subscribe_scheduler_chat(&tenant, &project_id, &session_id, resume)
        .map_or_else(|| StatusCode::NO_CONTENT.into_response(), sse_response))
}

async fn agent_scheduler_project_reply_target(
    AxumPath((project_id, task_id)): AxumPath<(String, String)>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Query(query): Query<vw_api_agent_scheduler::AgentSchedulerTaskReplyTargetQuery>,
) -> Result<Json<vw_api_agent_scheduler::AgentSchedulerTaskReplyTarget>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.reply_target(context, task_id, query.agent).await.map(Json)
}

async fn agent_scheduler_project_change_task_detail(
    AxumPath((project_id, task_id)): AxumPath<(String, String)>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(change): Json<AgentSchedulerTaskDetailChange>,
) -> Result<Json<AgentSchedulerTaskDetailDto>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.change_task_detail(context, task_id, change).await.map(Json)
}

async fn agent_scheduler_project_copy_task(
    AxumPath((project_id, task_id)): AxumPath<(String, String)>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(request): Json<AgentSchedulerCopyTaskRequest>,
) -> Result<Json<AgentSchedulerCopyTaskResponse>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.copy_task(context, task_id, request).await.map(Json)
}

async fn change_subtasks(
    AxumPath((project_id, parent_id)): AxumPath<(String, String)>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(request): Json<AgentSchedulerSubtaskBatchRequest>,
) -> Result<Json<AgentSchedulerSubtaskBatchResponse>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.change_subtasks(context, parent_id, request).await.map(Json)
}

#[derive(serde::Deserialize)]
struct TaskAttachmentName {
    name: String,
}

async fn upload_task_attachment(
    AxumPath((project_id, task_id)): AxumPath<(String, String)>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Query(attachment): Query<TaskAttachmentName>,
    content: Bytes,
) -> Result<Json<AgentSchedulerTaskAttachmentDto>, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    gateway.upload_task_attachment(context, task_id, attachment.name, content).await.map(Json)
}

async fn download_task_attachment(
    AxumPath((project_id, task_id, attachment_id)): AxumPath<(String, String, String)>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
) -> Result<Response, ApiError> {
    let context = resolve_project_context(tenant, &project_id).await?;
    let content = gateway.download_task_attachment(context, task_id, attachment_id).await?;
    Ok((
        [
            ("content-type", "application/octet-stream"),
            ("content-disposition", "attachment"),
            ("cache-control", "no-store"),
            ("x-content-type-options", "nosniff"),
        ],
        content,
    ).into_response())
}

async fn agent_scheduler_project_legacy_import(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerLegacyImportRequest>,
) -> Result<Json<AgentSchedulerLegacyImportResponse>, ApiError> {
    let project_path = resolve_project_context(tenant, &project_id).await?;
    gateway.import_legacy_tasks(project_id, project_path, body).await.map(Json)
}

async fn agent_scheduler_project_logs(
    AxumPath((project_id, task_id)): AxumPath<(String, String)>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
) -> Result<Json<AgentSchedulerTaskLogsResponse>, ApiError> {
    let project_path = resolve_project_context(tenant, &project_id).await?;
    gateway.task_logs(project_path, task_id).await.map(Json)
}

async fn agent_scheduler_project_artifacts(
    AxumPath((project_id, task_id)): AxumPath<(String, String)>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
) -> Result<Json<AgentSchedulerTaskArtifactsResponse>, ApiError> {
    let project_path = resolve_project_context(tenant, &project_id).await?;
    gateway.task_artifacts(project_path, task_id).await.map(Json)
}

async fn agent_scheduler_project_events(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Query(query): Query<AgentSchedulerProjectEventsQuery>,
) -> Result<Json<AgentSchedulerTaskBoardEventsResponse>, ApiError> {
    let project_path = resolve_project_context(tenant, &project_id).await?;
    gateway.task_board_events(project_id, project_path, query).await.map(Json)
}

async fn agent_scheduler_project_events_stream(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Query(query): Query<AgentSchedulerProjectEventsQuery>,
) -> Result<Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>>, ApiError> {
    let project_path = resolve_project_context(tenant, &project_id).await?;
    let response = gateway.task_board_events(project_id, project_path, query).await?;
    let events = response.events;
    let stream = stream::iter(events.into_iter().map(|event| {
        let data = serde_json::to_string(&event).unwrap_or_else(|_| "{}".to_string());
        Ok(Event::default().event("agent_scheduler").data(data))
    }));
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

async fn agent_scheduler_project_wake(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerProjectWakeRequest>,
) -> Result<Json<AgentSchedulerProjectWakeResponse>, ApiError> {
    let project_path = resolve_project_context(tenant, &project_id).await?;
    gateway.wake_project(project_id, project_path, body).await.map(Json)
}

pub async fn agent_scheduler_project_drain_outbox(
    AxumPath(project_id): AxumPath<String>,
    Extension(tenant): Extension<TenantScope>,
    Extension(gateway): Extension<SharedAgentSchedulerGateway>,
    Json(body): Json<AgentSchedulerProjectOutboxDrainRequest>,
) -> Result<Json<AgentSchedulerProjectOutboxDrainResponse>, ApiError> {
    let project_path = resolve_project_context(tenant, &project_id).await?;
    gateway.drain_project_outbox(project_path, body).await.map(Json)
}

pub async fn resolve_project_context(
    tenant: TenantScope,
    project_id: &str,
) -> Result<AgentSchedulerContext, ApiError> {
    let project_scope = ProjectScope::new(tenant, ProjectId::from(project_id))
        .map_err(|error| ApiError::bad_request(error.to_string()))?;
    let project = project::visible_project(&project_scope)
        .await
        .map_err(|error| ApiError::bad_request(error.to_string()))?
        .ok_or_else(|| ApiError::not_found("project not found"))?;
    AgentSchedulerContext::new(AgentSchedulerScope::new(project_scope), project.worktree)
        .map_err(|error| ApiError::internal(error.to_string()))
}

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
    AgentSchedulerScopeDto, AgentSchedulerSelectWorkflowRequest, AgentSchedulerTaskArtifactsResponse,
    AgentSchedulerTaskBoardEventsResponse, AgentSchedulerTaskBoardStatusResponse,
    AgentSchedulerTaskBoardWorkflowResponse, AgentSchedulerTaskGraphResponse,
    AgentSchedulerTaskBoardTaskDto,
    AgentSchedulerTaskLogsResponse, AgentSchedulerTaskMetadataUpdateRequest,
    AgentSchedulerTaskMetadataUpdateResponse, AgentSchedulerWakeRequest,
    AgentSchedulerWakeResponse, AgentSchedulerUpdateWorkflowHandoffRequest,
};

use super::GatewaySchedulerClient;
use gateway_chat_stream::{
    GatewayChatStreamEvent, GatewayStreamAttemptResult, parse_stream_event, stream_json_sse,
};
use vw_api_transport::ProjectId;
use vw_api_agent_scheduler::{
    AgentSchedulerCopyTaskRequest, AgentSchedulerCopyTaskResponse,
    AgentSchedulerSubtaskBatchRequest, AgentSchedulerSubtaskBatchResponse,
    AgentSchedulerTaskDetailChange, AgentSchedulerTaskDetailDto, AgentSchedulerWorkLogsQuery,
    AgentSchedulerWorkLogsResponse, AgentSchedulerWorkProjectSnapshotDto,
};
#[cfg(not(target_arch = "wasm32"))]
use vw_api_agent_scheduler::{
    AgentSchedulerTaskAttachmentDto, MAX_TASK_ATTACHMENT_BYTES,
};

impl GatewaySchedulerClient {
    /// 创建或复用 Agent Scheduler 任务。
    pub async fn agent_scheduler_create_task(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerCreateTaskRequest,
    ) -> Result<AgentSchedulerCreateTaskResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        self.transport.post_json(&format!("{}/tasks", agent_scheduler_project_path(scope)), &[], request)
            .await
    }

    /// Generate an editable task preview in the authorized project.
    pub async fn agent_scheduler_create_task_draft(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &vw_api_agent_scheduler::AgentSchedulerTaskCreationDraftRequest,
    ) -> Result<vw_api_agent_scheduler::AgentSchedulerTaskCreationDraft, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = format!("{}/draft", agent_scheduler_tasks_path(scope));
        let endpoint = self.transport.endpoint();
        let builder = self.transport.client().post(format!("{}{path}", endpoint.base_url())).json(request);
        // Leave time for the gateway to return its response after the 120-second draft deadline.
        #[cfg(not(target_arch = "wasm32"))]
        let builder = builder.timeout(std::time::Duration::from_secs(125));
        let response = gateway_http::apply_request_context(builder, endpoint)
            .send()
            .await
            .map_err(|error| gateway_http::transport_error("POST", endpoint, &path, error))?;
        gateway_http::parse_json_response("POST", endpoint, &path, response).await
    }

    /// Confirm an edited tree in the authorized project.
    pub async fn agent_scheduler_create_task_tree(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &vw_api_agent_scheduler::AgentSchedulerTaskCreationTreeRequest,
    ) -> Result<vw_api_agent_scheduler::AgentSchedulerTaskCreationTreeResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = format!("{}/tree", agent_scheduler_tasks_path(scope));
        self.transport.post_json(&path, &[], request).await
    }

    /// 发送 Agent Scheduler 桌面任务板命令。
    pub async fn agent_scheduler_command(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerCommandRequest,
    ) -> Result<AgentSchedulerCommandResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_command_path(scope);
        self.transport.post_json(&path, &[], request).await
    }

    /// 批量发送 Agent Scheduler 桌面任务板命令。
    pub async fn agent_scheduler_bulk_command(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerBulkCommandRequest,
    ) -> Result<AgentSchedulerBulkCommandResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_bulk_command_path(scope);
        self.transport.post_json(&path, &[], request).await
    }

    /// 拉取 Agent Scheduler 桌面任务板任务快照。
    pub async fn agent_scheduler_status(
        &self,
        scope: &AgentSchedulerScopeDto,
    ) -> Result<AgentSchedulerTaskBoardStatusResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_tasks_path(scope);
        self.transport.get_json(&path, &[]).await
    }

    pub async fn agent_scheduler_work_tasks(
        &self,
        exclude_project_id: Option<&ProjectId>,
    ) -> Result<Vec<AgentSchedulerWorkProjectSnapshotDto>, String> {
        let query = exclude_project_id.into_iter()
            .map(|id| ("exclude_project_id".into(), id.as_ref().to_owned()))
            .collect::<Vec<_>>();
        self.transport
            .get_json("/v1/agent-scheduler/tasks", &query)
            .await
    }

    pub async fn agent_scheduler_project_progress(
        &self,
        scope: &AgentSchedulerScopeDto,
        utc_offset_minutes: i16,
    ) -> Result<vw_api_agent_scheduler::AgentSchedulerProjectProgressHistory, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = format!("{}/progress", agent_scheduler_project_path(scope));
        self.transport
            .get_json(&path, &[("utc_offset_minutes".into(), utc_offset_minutes.to_string())])
            .await
    }

    pub async fn agent_scheduler_project_activity(
        &self,
        scope: &AgentSchedulerScopeDto,
        before: Option<&vw_api_agent_scheduler::AgentSchedulerProjectActivityCursor>,
        limit: usize,
    ) -> Result<vw_api_agent_scheduler::AgentSchedulerProjectActivityPage, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = format!("{}/activity", agent_scheduler_project_path(scope));
        let mut query = vec![("limit".to_owned(), limit.to_string())];
        if let Some(cursor) = before {
            query.push(("before".to_owned(), serde_json::to_string(cursor).map_err(|error| error.to_string())?));
        }
        self.transport.get_json(&path, &query).await
    }

    /// 拉取 Agent Scheduler 项目任务图及实时就绪性快照。
    pub async fn agent_scheduler_task_graph(
        &self,
        scope: &AgentSchedulerScopeDto,
    ) -> Result<AgentSchedulerTaskGraphResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_task_graph_path(scope);
        self.transport.get_json(&path, &[]).await
    }

    /// 完整替换 Agent Scheduler 项目任务图。
    pub async fn agent_scheduler_replace_task_graph(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerReplaceTaskGraphRequest,
    ) -> Result<AgentSchedulerTaskGraphResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_task_graph_path(scope);
        self.transport.put_json(&path, &[], request).await
    }

    /// 拉取 Agent Scheduler 桌面任务板 workflow 快照。
    pub async fn agent_scheduler_workflow(
        &self,
        scope: &AgentSchedulerScopeDto,
    ) -> Result<AgentSchedulerTaskBoardWorkflowResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_workflow_path(scope);
        self.transport.get_json(&path, &[]).await
    }

    /// 选用项目工作流并返回实际保存的调度快照。
    pub async fn agent_scheduler_select_workflow(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerSelectWorkflowRequest,
    ) -> Result<AgentSchedulerTaskBoardWorkflowResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_workflow_path(scope);
        self.transport.put_json(&path, &[], request).await
    }

    pub async fn agent_scheduler_update_workflow_handoff(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerUpdateWorkflowHandoffRequest,
    ) -> Result<AgentSchedulerTaskBoardWorkflowResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        self.transport.patch_json(&agent_scheduler_workflow_path(scope), &[], request).await
    }

    pub async fn agent_scheduler_task_labels(
        &self,
        scope: &AgentSchedulerScopeDto,
    ) -> Result<Vec<AgentSchedulerTaskLabelDto>, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        self.transport.get_json(&format!("{}/labels", agent_scheduler_project_path(scope)), &[]).await
    }

    pub async fn agent_scheduler_mutate_task_labels(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerTaskLabelMutation,
    ) -> Result<Vec<AgentSchedulerTaskLabelDto>, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        self.transport.post_json(&format!("{}/labels", agent_scheduler_project_path(scope)), &[], request).await
    }

    pub async fn agent_scheduler_task_modules(
        &self,
        scope: &AgentSchedulerScopeDto,
    ) -> Result<Vec<AgentSchedulerTaskModuleDto>, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        self.transport.get_json(&format!("{}/modules", agent_scheduler_project_path(scope)), &[]).await
    }

    pub async fn agent_scheduler_mutate_task_modules(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerTaskModuleMutation,
    ) -> Result<Vec<AgentSchedulerTaskModuleDto>, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        self.transport.post_json(&format!("{}/modules", agent_scheduler_project_path(scope)), &[], request).await
    }

    pub async fn agent_scheduler_task_releases(
        &self,
        scope: &AgentSchedulerScopeDto,
    ) -> Result<AgentSchedulerTaskReleaseCatalog, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        self.transport.get_json(&format!("{}/releases", agent_scheduler_project_path(scope)), &[]).await
    }

    pub async fn agent_scheduler_mutate_task_releases(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerTaskReleaseMutation,
    ) -> Result<AgentSchedulerTaskReleaseCatalog, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        self.transport.post_json(&format!("{}/releases", agent_scheduler_project_path(scope)), &[], request).await
    }

    pub async fn agent_scheduler_task_properties(
        &self,
        scope: &AgentSchedulerScopeDto,
    ) -> Result<Vec<AgentSchedulerTaskPropertyDto>, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        self.transport.get_json(&format!("{}/properties", agent_scheduler_project_path(scope)), &[]).await
    }

    pub async fn agent_scheduler_mutate_task_properties(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerTaskPropertyMutation,
    ) -> Result<Vec<AgentSchedulerTaskPropertyDto>, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        self.transport.post_json(&format!("{}/properties", agent_scheduler_project_path(scope)), &[], request).await
    }



    /// 更新 Agent Scheduler 任务板任务元数据投影。
    pub async fn agent_scheduler_update_task_metadata(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
        request: &AgentSchedulerTaskMetadataUpdateRequest,
    ) -> Result<AgentSchedulerTaskMetadataUpdateResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_task_metadata_path(scope, task_id);
        self.transport.patch_json(&path, &[], request).await
    }

    pub async fn agent_scheduler_work_logs(
        &self,
        scope: &AgentSchedulerScopeDto,
        range: &AgentSchedulerWorkLogsQuery,
    ) -> Result<AgentSchedulerWorkLogsResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = format!("{}/work-logs", agent_scheduler_project_path(scope));
        let mut query = vec![
            ("start_ms".to_owned(), range.start_ms.0.to_string()),
            ("end_ms".to_owned(), range.end_ms.0.to_string()),
            ("summary_start_ms".to_owned(), range.summary_start_ms.0.to_string()),
            ("summary_end_ms".to_owned(), range.summary_end_ms.0.to_string()),
        ];
        if let Some(split) = range.summary_split_ms {
            query.push(("summary_split_ms".to_owned(), split.0.to_string()));
        }
        if range.include_ai {
            query.push(("include_ai".to_owned(), true.to_string()));
        }
        self.transport.get_json(&path, &query).await
    }

    pub async fn agent_scheduler_task_detail(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
    ) -> Result<AgentSchedulerTaskDetailDto, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        self.transport.get_json(&agent_scheduler_task_detail_path(scope, task_id), &[]).await
    }

    /// Observe the most recent turn, resuming after the supplied event if it belongs to that turn.
    pub async fn agent_scheduler_task_session_stream(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
        session_id: &str,
        resume: Option<(&str, u64)>,
        mut on_event: impl FnMut(u64, GatewayChatStreamEvent) -> bool,
    ) -> Result<GatewayStreamAttemptResult, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = format!(
            "{}/{}/sessions/{}/stream",
            agent_scheduler_tasks_path(scope),
            encode_path_segment(task_id),
            encode_path_segment(session_id),
        );
        let query = resume.map_or_else(Vec::new, |(assistant_id, after)| {
            vec![("assistant_id".into(), assistant_id.to_owned()), ("after".into(), after.to_string())]
        });
        let mut terminated = false;
        let result = stream_json_sse(self.transport.endpoint(), &path, &query, |frame| {
            let event = parse_stream_event(frame.data);
            let is_terminal = matches!(
                event,
                GatewayChatStreamEvent::Done { .. } | GatewayChatStreamEvent::Error(_)
            );
            let keep_reading = on_event(frame.id.unwrap_or_default(), event);
            terminated = keep_reading && is_terminal;
            keep_reading && !is_terminal
        })
        .await?;
        Ok(if terminated { GatewayStreamAttemptResult::Terminated } else { result })
    }

    pub async fn agent_scheduler_reply_target(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
        agent: Option<&str>,
    ) -> Result<vw_api_agent_scheduler::AgentSchedulerTaskReplyTarget, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = format!("{}/{}/reply-target", agent_scheduler_tasks_path(scope), encode_path_segment(task_id));
        let query = agent.map(|agent| ("agent".into(), agent.to_owned()));
        self.transport.get_json(&path, query.as_slice()).await
    }

    pub async fn agent_scheduler_change_task_detail(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
        change: &AgentSchedulerTaskDetailChange,
    ) -> Result<AgentSchedulerTaskDetailDto, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        self.transport.patch_json(&agent_scheduler_task_detail_path(scope, task_id), &[], change).await
    }

    pub async fn agent_scheduler_copy_task(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
        request: &AgentSchedulerCopyTaskRequest,
    ) -> Result<AgentSchedulerCopyTaskResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = format!(
            "{}/tasks/{}/copy",
            agent_scheduler_project_path(scope),
            encode_path_segment(task_id)
        );
        self.transport.post_json(&path, &[], request).await
    }

    pub async fn agent_scheduler_change_subtasks(
        &self,
        scope: &AgentSchedulerScopeDto,
        parent_id: &str,
        request: &AgentSchedulerSubtaskBatchRequest,
    ) -> Result<AgentSchedulerSubtaskBatchResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = format!("{}/tasks/{}/children", agent_scheduler_project_path(scope), encode_path_segment(parent_id));
        self.transport.patch_json(&path, &[], request).await
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub async fn agent_scheduler_upload_task_attachment(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
        name: &str,
        content: Vec<u8>,
    ) -> Result<AgentSchedulerTaskAttachmentDto, String> {
        let size = content.len();
        self.send_task_attachment(scope, task_id, name, content.into(), size).await
    }

    /// Reports bytes handed to the HTTP transport. A successful response confirms storage.
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn agent_scheduler_upload_task_attachment_with_progress(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
        name: &str,
        content: Vec<u8>,
        mut on_progress: impl FnMut(usize) + Send + 'static,
    ) -> Result<AgentSchedulerTaskAttachmentDto, String> {
        const CHUNK_SIZE: usize = 64 * 1024;
        let content = bytes::Bytes::from(content);
        let size = content.len();
        let chunks = (0..size).step_by(CHUNK_SIZE).map(move |offset| {
            let end = (offset + CHUNK_SIZE).min(size);
            on_progress(end);
            Ok::<_, std::convert::Infallible>(content.slice(offset..end))
        });
        let body = reqwest::Body::wrap_stream(futures_util::stream::iter(chunks));
        self.send_task_attachment(scope, task_id, name, body, size).await
    }

    #[cfg(not(target_arch = "wasm32"))]
    async fn send_task_attachment(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
        name: &str,
        content: reqwest::Body,
        size: usize,
    ) -> Result<AgentSchedulerTaskAttachmentDto, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_attachments_path(scope, task_id);
        let endpoint = self.transport.endpoint();
        let request = self
            .transport
            .native_transport()?
            .post(format!("{}{path}", endpoint.base_url()))
            .query(&[("name", name)])
            .header("content-type", "application/octet-stream")
            .header("content-length", size.to_string())
            .body(content);
        let response =
            gateway_http::apply_request_context(request, endpoint).send().await.map_err(
                |error| gateway_http::transport_error("POST", endpoint, &path, error.without_url()),
            )?;
        gateway_http::parse_json_response("POST", endpoint, &path, response).await
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub async fn agent_scheduler_download_task_attachment(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
        attachment_id: &str,
    ) -> Result<Vec<u8>, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = format!(
            "{}/{}",
            agent_scheduler_attachments_path(scope, task_id),
            encode_path_segment(attachment_id),
        );
        let endpoint = self.transport.endpoint();
        let request = self.transport.native_transport()?.get(format!("{}{path}", endpoint.base_url()));
        let mut response = gateway_http::apply_request_context(request, endpoint)
            .send()
            .await
            .map_err(|error| gateway_http::transport_error("GET", endpoint, &path, error))?;
        if !response.status().is_success() {
            return Err(gateway_http::response_error("GET", endpoint, &path, response).await);
        }
        if response.content_length().is_some_and(|length| length > MAX_TASK_ATTACHMENT_BYTES as u64) {
            return Err("task attachment exceeds the size limit".into());
        }
        let mut content = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|error| {
            gateway_http::transport_error("GET", endpoint, &path, error)
        })? {
            if chunk.len() > MAX_TASK_ATTACHMENT_BYTES - content.len() {
                return Err("task attachment exceeds the size limit".into());
            }
            content.extend_from_slice(&chunk);
        }
        Ok(content)
    }

    /// 导入旧桌面任务到 Agent Scheduler。
    pub async fn agent_scheduler_import_legacy_tasks(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerLegacyImportRequest,
    ) -> Result<AgentSchedulerLegacyImportResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_legacy_import_path(scope);
        self.transport.post_json(&path, &[], request).await
    }

    /// 拉取 Agent Scheduler 桌面任务板日志。
    pub async fn agent_scheduler_logs(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
    ) -> Result<AgentSchedulerTaskLogsResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_logs_path(scope, task_id);
        self.transport.get_json(&path, &[]).await
    }

    /// 拉取 Agent Scheduler 桌面任务板产物。
    pub async fn agent_scheduler_artifacts(
        &self,
        scope: &AgentSchedulerScopeDto,
        task_id: &str,
    ) -> Result<AgentSchedulerTaskArtifactsResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_artifacts_path(scope, task_id);
        self.transport.get_json(&path, &[]).await
    }

    /// 按 cursor 拉取 Agent Scheduler 桌面任务板事件。
    pub async fn agent_scheduler_events(
        &self,
        scope: &AgentSchedulerScopeDto,
        after_cursor: Option<i64>,
    ) -> Result<AgentSchedulerTaskBoardEventsResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_events_path(scope);
        let query = after_cursor
            .map(|cursor| vec![("after_cursor".to_string(), cursor.to_string())])
            .unwrap_or_default();
        self.transport.get_json(&path, &query).await
    }

    /// 构造 Agent Scheduler 事件 SSE 相对路径，供 EventSource 客户端复用。
    pub fn agent_scheduler_events_stream_path(
        scope: &AgentSchedulerScopeDto,
        after_cursor: Option<i64>,
    ) -> String {
        let mut path = agent_scheduler_events_stream_path(scope);
        if let Some(cursor) = after_cursor {
            path.push_str("?after_cursor=");
            path.push_str(&cursor.to_string());
        }
        path
    }

    /// 唤醒 Agent Scheduler 调度器。
    pub async fn agent_scheduler_wake(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerWakeRequest,
    ) -> Result<AgentSchedulerWakeResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_wake_path(scope);
        self.transport.post_json(&path, &[], request).await
    }

    /// 获取 Agent Scheduler outbox 待投递消息。
    pub async fn agent_scheduler_drain_outbox(
        &self,
        scope: &AgentSchedulerScopeDto,
        request: &AgentSchedulerOutboxDrainRequest,
    ) -> Result<AgentSchedulerOutboxDrainResponse, String> {
        self.ensure_scheduler_tenant_scope(scope)?;
        let path = agent_scheduler_outbox_drain_path(scope);
        self.transport.post_json(&path, &[], request).await
    }

    fn ensure_scheduler_tenant_scope(&self, scope: &AgentSchedulerScopeDto) -> Result<(), String> {
        if scope.project_scope().tenant_scope() != self.transport.endpoint().tenant_scope() {
            return Err("tenant scope does not match gateway endpoint tenant scope".to_string());
        }
        Ok(())
    }
}

fn agent_scheduler_project_path(scope: &AgentSchedulerScopeDto) -> String {
    format!(
        "/v1/agent-scheduler/projects/{}",
        encode_path_segment(scope.project_scope().project_id().as_ref())
    )
}

fn agent_scheduler_command_path(scope: &AgentSchedulerScopeDto) -> String {
    format!("{}/commands", agent_scheduler_project_path(scope))
}

fn agent_scheduler_bulk_command_path(scope: &AgentSchedulerScopeDto) -> String {
    format!("{}/bulk", agent_scheduler_command_path(scope))
}

fn agent_scheduler_tasks_path(scope: &AgentSchedulerScopeDto) -> String {
    format!("{}/tasks", agent_scheduler_project_path(scope))
}

fn agent_scheduler_task_graph_path(scope: &AgentSchedulerScopeDto) -> String {
    format!("{}/task-graph", agent_scheduler_project_path(scope))
}

fn agent_scheduler_workflow_path(scope: &AgentSchedulerScopeDto) -> String {
    format!("{}/workflow", agent_scheduler_project_path(scope))
}

fn agent_scheduler_task_metadata_path(scope: &AgentSchedulerScopeDto, task_id: &str) -> String {
    format!(
        "{}/tasks/{}/metadata",
        agent_scheduler_project_path(scope),
        encode_path_segment(task_id)
    )
}

fn agent_scheduler_task_detail_path(scope: &AgentSchedulerScopeDto, task_id: &str) -> String {
    format!("{}/tasks/{}/detail", agent_scheduler_project_path(scope), encode_path_segment(task_id))
}

#[cfg(not(target_arch = "wasm32"))]
fn agent_scheduler_attachments_path(scope: &AgentSchedulerScopeDto, task_id: &str) -> String {
    format!(
        "{}/tasks/{}/attachments",
        agent_scheduler_project_path(scope),
        encode_path_segment(task_id),
    )
}

fn agent_scheduler_legacy_import_path(scope: &AgentSchedulerScopeDto) -> String {
    format!("{}/legacy-import", agent_scheduler_project_path(scope))
}

fn agent_scheduler_logs_path(scope: &AgentSchedulerScopeDto, task_id: &str) -> String {
    format!("{}/tasks/{}/logs", agent_scheduler_project_path(scope), encode_path_segment(task_id))
}

fn agent_scheduler_artifacts_path(scope: &AgentSchedulerScopeDto, task_id: &str) -> String {
    format!(
        "{}/tasks/{}/artifacts",
        agent_scheduler_project_path(scope),
        encode_path_segment(task_id)
    )
}

fn agent_scheduler_events_path(scope: &AgentSchedulerScopeDto) -> String {
    format!("{}/events", agent_scheduler_project_path(scope))
}

fn agent_scheduler_events_stream_path(scope: &AgentSchedulerScopeDto) -> String {
    format!("{}/stream", agent_scheduler_events_path(scope))
}

fn agent_scheduler_wake_path(scope: &AgentSchedulerScopeDto) -> String {
    format!("{}/wake", agent_scheduler_project_path(scope))
}

fn agent_scheduler_outbox_drain_path(scope: &AgentSchedulerScopeDto) -> String {
    format!("{}/outbox/drain", agent_scheduler_project_path(scope))
}

fn encode_path_segment(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(char::from(byte));
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

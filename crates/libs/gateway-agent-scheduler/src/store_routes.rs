use super::*;
use std::collections::BTreeSet;
use task_scheduler::store::tasks::{
    TaskBoardCreateInputError, TaskTreeCreateConflict, TaskTreeCreateNode,
};
use vw_api_agent_scheduler::{
    AgentSchedulerCopyTaskRequest, AgentSchedulerCopyTaskResponse,
    AgentSchedulerSubtaskBatchRequest, AgentSchedulerSubtaskBatchResponse,
    AgentSchedulerSubtaskChange, AgentSchedulerTaskAttachmentDto,
    AgentSchedulerTaskBoardCreateDetailsDto, AgentSchedulerTaskCreationTreeRequest,
    AgentSchedulerTaskCreationTreeResponse, AgentSchedulerTaskDetailChange,
    AgentSchedulerTaskDetailDto, AgentSchedulerTaskExecutionDto,
    AgentSchedulerUpdateWorkflowHandoffRequest, AgentSchedulerWorkLogsQuery,
    AgentSchedulerWorkLogsResponse, MAX_TASK_ATTACHMENT_BYTES, MAX_TASK_ATTACHMENTS,
    TASK_BOARD_CREATE_DETAILS_METADATA_KEY, valid_task_attachment_name,
};
use vw_api_agent_scheduler::{AgentSchedulerTaskReleaseDto, AgentSchedulerTaskReleaseProgress};
fn map_task_tree_error(error: anyhow::Error) -> ApiError {
    if error.is::<TaskTreeCreateConflict>() {
        ApiError::conflict(error.to_string())
    } else if error.is::<TaskBoardCreateInputError>() {
        map_bad_request(error)
    } else {
        map_scheduler_error(error)
    }
}

fn task_tree_response(
    tasks: Vec<StoredAgentTask>,
) -> Result<AgentSchedulerTaskCreationTreeResponse, ApiError> {
    let root = tasks.first().ok_or_else(|| ApiError::internal("task tree is empty"))?;
    Ok(AgentSchedulerTaskCreationTreeResponse {
        root_task_id: root.id.as_str().to_owned(),
        tasks: tasks.into_iter().map(task_to_dto).collect::<Result<_, _>>()?,
    })
}

#[async_trait]
impl<H: GatewayExecutorHost> AgentSchedulerGateway for StoreBackedAgentSchedulerGateway<H> {
    async fn create_task(
        &self,
        _request: AgentSchedulerCreateTaskRequest,
    ) -> Result<AgentSchedulerCreateTaskResponse, ApiError> {
        Err(ApiError::bad_request("explicit agent scheduler scope is required"))
    }

    async fn create_task_scoped(
        &self,
        context: AgentSchedulerContext,
        request: AgentSchedulerCreateTaskRequest,
    ) -> Result<AgentSchedulerCreateTaskResponse, ApiError> {
        let dispatch_lock = self.project_dispatch_lock(&context);
        let _dispatch_guard = dispatch_lock.lock().await;
        let generate_task_id = request.generate_task_id;
        let mut task = new_task_from_request(request)?;
        let details = task
            .metadata
            .as_object_mut()
            .and_then(|metadata| metadata.remove(TASK_BOARD_CREATE_DETAILS_METADATA_KEY))
            .map(|mut value| {
                if let Some(details) = value.as_object_mut() {
                    details.remove("execution_agent");
                }
                serde_json::from_value::<AgentSchedulerTaskBoardCreateDetailsDto>(value)
            })
            .transpose()
            .map_err(|error| {
                ApiError::bad_request(format!("invalid task board create details: {error}"))
            })?;
        let task_id = task.id.clone();
        let existed = self
            .store
            .load_task_for_creation(&context, &task_id, generate_task_id)
            .map_err(map_scheduler_error)?
            .is_some();
        if !existed {
            if task.metadata.is_null() {
                task.metadata = json!({});
            }
            if let Some(metadata) = task.metadata.as_object_mut() {
                task_scheduler::task_board::clear_workflow_step_metadata(metadata);
                metadata.remove(task_scheduler::task_board::detail::REPLY_PROFILE_KEY);
                metadata.insert(
                    task_scheduler::task_board::detail::CREATOR_KEY.to_owned(),
                    json!(context.scope().project_scope().user_id().as_ref()),
                );
            }
        }
        if !existed && task.kind == AgentTaskKind::Finite {
            let workflow =
                load_dispatch_workflow(&self.store, &context).map_err(map_scheduler_error)?;
            let key = string_field(&task.metadata, "task_board.status_key")
                .unwrap_or_else(|| workflow.initial_status_key.clone());
            self.validate_step_handoff(&context, &key, &workflow).await?;
            let metadata = task
                .metadata
                .as_object_mut()
                .ok_or_else(|| ApiError::bad_request("task metadata must be an object"))?;
            task.status =
                task_scheduler::task_board::apply_workflow_status(&workflow, &key, metadata)
                    .map_err(map_bad_request)?;
            task_scheduler::scheduler::one_shot::validate_new(&task).map_err(map_bad_request)?;
        }
        let (stored, created) = self
            .store
            .create_task_with_numbering(&context, task, details, generate_task_id)
            .map_err(|error| {
                if error.is::<TaskBoardCreateInputError>() {
                    map_bad_request(error)
                } else {
                    map_scheduler_error(error)
                }
            })?;
        if created {
            append_task_created_event(&self.store, &context, &stored)?;
            if stored.status == AgentTaskStatus::Queued && !task_is_archived(&stored) {
                self.wake_after_handoff(&context)?;
            } else {
                self.note_scheduled_due_timestamp(stored.next_scheduled_at.as_deref());
            }
        }

        Ok(AgentSchedulerCreateTaskResponse {
            task_id: stored.id.as_str().to_string(),
            task: task_to_dto(stored)?,
        })
    }

    async fn create_task_tree_scoped(
        &self,
        context: AgentSchedulerContext,
        mut request: AgentSchedulerTaskCreationTreeRequest,
    ) -> Result<AgentSchedulerTaskCreationTreeResponse, ApiError> {
        if context.scope().project_scope().project_id() != &request.project_id {
            return Err(ApiError::bad_request("task tree project does not match the route"));
        }
        let request_id = uuid::Uuid::parse_str(&request.request_id)
            .map_err(|_| ApiError::bad_request("task tree request ID must be a UUID"))?;
        request.request_id = request_id.to_string();
        let request_content =
            serde_json::to_vec(&request).map_err(|error| map_scheduler_error(error.into()))?;
        let dispatch_lock = self.project_dispatch_lock(&context);
        let _dispatch_guard = dispatch_lock.lock().await;
        if let Some(tasks) = self
            .store
            .replay_task_tree(&context, request_id, &request_content)
            .map_err(map_task_tree_error)?
        {
            return task_tree_response(tasks);
        }

        crate::task_creation_draft::validate_edited_tree(&mut request.draft)?;
        let workflow =
            load_dispatch_workflow(&self.store, &context).map_err(map_scheduler_error)?;
        let status_key =
            request.status_key.as_deref().map(str::trim).unwrap_or(&workflow.initial_status_key);
        self.validate_step_handoff(&context, status_key, &workflow).await?;
        if !request.draft.children.is_empty() && status_key != workflow.initial_status_key {
            self.validate_step_handoff(&context, &workflow.initial_status_key, &workflow).await?;
        }

        let creator = context.scope().project_scope().user_id().as_ref();
        let mut root_metadata = serde_json::Map::new();
        if let Some(assignee) = &request.assignee {
            let assignee = task_scheduler::task_board::detail::validate_assignee(assignee)
                .map_err(map_bad_request)?;
            root_metadata.insert("assignee".into(), json!(assignee));
        }
        if let Some(priority) = request.priority {
            root_metadata.insert("priority".into(), json!(priority));
        }
        if let Some(order_no) = request.order_no {
            root_metadata.insert("order_no".into(), json!(order_no));
        }
        for (key, ids) in [
            (vw_api_agent_scheduler::TASK_LABEL_IDS_METADATA_KEY, request.label_ids),
            (vw_api_agent_scheduler::TASK_MODULE_IDS_METADATA_KEY, request.module_ids),
            (
                vw_api_agent_scheduler::TASK_AFFECTED_VERSION_IDS_METADATA_KEY,
                request.affected_version_ids,
            ),
            (vw_api_agent_scheduler::TASK_RELEASE_IDS_METADATA_KEY, request.release_ids),
        ] {
            if !ids.is_empty() {
                root_metadata.insert(key.into(), json!(ids));
            }
        }
        let task_id = TaskId::new(request.request_id).map_err(map_bad_request)?;
        let spec_uri = format!("task-board/{request_id}/spec.md");
        let meta_uri = format!("task-board/{request_id}/meta.json");
        let now = current_timestamp_ms();
        let mut nodes = Vec::new();
        let mut pending = vec![(None, request.draft, request.details, root_metadata, status_key)];
        while let Some((parent_index, draft, details, mut metadata, key)) = pending.pop() {
            metadata.insert("prompt".into(), json!(draft.description));
            metadata.insert(task_scheduler::task_board::detail::CREATOR_KEY.into(), json!(creator));
            let status =
                task_scheduler::task_board::apply_workflow_status(&workflow, key, &mut metadata)
                    .map_err(map_bad_request)?;
            let index = nodes.len();
            let task = NewAgentTask {
                id: task_id.clone(),
                title: draft.title,
                kind: AgentTaskKind::Finite,
                status,
                spec_uri: spec_uri.clone(),
                meta_uri: meta_uri.clone(),
                assigned_to: None,
                team_id: None,
                room_id: None,
                project_room_id: None,
                delegated_to_team: None,
                schedule: None,
                timezone: None,
                next_scheduled_at: None,
                last_executed_at: None,
                dag: Vec::new(),
                metadata: Value::Object(metadata),
                created_at_ms: now,
            };
            pending.extend(draft.children.into_iter().rev().map(|child| {
                let details = AgentSchedulerTaskBoardCreateDetailsDto {
                    subtask_phase: child.subtask_phase,
                    ..Default::default()
                };
                (
                    Some(index),
                    child,
                    details,
                    serde_json::Map::new(),
                    workflow.initial_status_key.as_str(),
                )
            }));
            nodes.push(TaskTreeCreateNode { task, parent_index, details });
        }

        let (tasks, created) = self
            .store
            .create_task_tree(&context, request_id, &request_content, nodes)
            .map_err(map_task_tree_error)?;
        if created
            && tasks
                .iter()
                .any(|task| task.status == AgentTaskStatus::Queued && !task_is_archived(task))
        {
            self.wake_after_handoff(&context)?;
        }
        task_tree_response(tasks)
    }

    async fn list_tasks(
        &self,
        query: AgentSchedulerTasksQuery,
    ) -> Result<AgentSchedulerTasksResponse, ApiError> {
        let project_path = parse_project_path(&query.project_path)?;
        let tasks = self
            .store
            .list_active_tasks(&project_path, AgentTaskFilter::default())
            .map_err(map_scheduler_error)?
            .into_iter()
            .filter(|task| !task_is_archived(task))
            .map(task_to_dto)
            .collect::<Result<_, _>>()?;
        Ok(AgentSchedulerTasksResponse { tasks })
    }

    async fn wake(
        &self,
        request: AgentSchedulerWakeRequest,
    ) -> Result<AgentSchedulerWakeResponse, ApiError> {
        let project_path = parse_project_path(&request.project_path)?;
        self.store.initialize_project(&project_path).map_err(map_scheduler_error)?;
        let dispatch_lock = self.project_dispatch_lock(&project_path);
        let _dispatch_guard = dispatch_lock.lock().await;
        let context = owned_scheduler_context(&project_path)?;
        if !self.automatic_dispatch_enabled(&context).await? {
            return Ok(wake_response_from_outcome(None));
        }
        self.apply_policy_tick(None, &project_path, request.now_ms, false).await?;
        let max_concurrent = normalize_project_wake_max_concurrent(request.max_concurrent);
        let outcome = match ready_queued_finite_task(&self.store, &project_path, None)
            .map_err(map_scheduler_error)?
        {
            Some(task) if self.automatic_dispatch_enabled(&context).await? => {
                self.run_local_task(context, task.id, request.now_ms, max_concurrent).await?
            }
            _ => None,
        };
        Ok(wake_response_from_outcome(outcome))
    }

    async fn recover(
        &self,
        request: AgentSchedulerRecoveryRequest,
    ) -> Result<AgentSchedulerRecoveryResponse, ApiError> {
        let project_path = parse_project_path(&request.project_path)?;
        self.store.initialize_project(&project_path).map_err(map_scheduler_error)?;
        let engine = RecoveryEngine::new(&self.store);
        let outcome = engine
            .reconcile_once(&project_path, request.now_ms)
            .await
            .map_err(map_scheduler_error)?;
        Ok(recovery_response_from_outcome(outcome))
    }

    async fn list_events(
        &self,
        query: AgentSchedulerEventsQuery,
    ) -> Result<AgentSchedulerEventsResponse, ApiError> {
        let project_path = parse_project_path(&query.project_path)?;
        let limit = query.limit.unwrap_or(DEFAULT_EVENT_LIMIT).min(MAX_EVENT_LIMIT);
        let events = self
            .store
            .list_events_after(&project_path, query.after_cursor, limit)
            .map_err(map_scheduler_error)?;
        let cursor = events.last().map_or(query.after_cursor.unwrap_or(0), |event| event.cursor);
        let events = events.into_iter().map(event_to_dto).collect();
        Ok(AgentSchedulerEventsResponse { cursor, events })
    }

    async fn drain_outbox(
        &self,
        request: AgentSchedulerOutboxDrainRequest,
    ) -> Result<AgentSchedulerOutboxDrainResponse, ApiError> {
        let project_path = parse_project_path(&request.project_path)?;
        let limit = request.limit.unwrap_or(DEFAULT_OUTBOX_DRAIN_LIMIT).min(MAX_OUTBOX_DRAIN_LIMIT);
        let dispatch_adapter = LocalOnlyDispatchAdapter;
        let dispatcher = OutboxDispatcher::new(&self.store, &dispatch_adapter);
        let (summary, messages) = dispatcher
            .drain_messages_once(&project_path, request.now_ms, limit)
            .await
            .map_err(map_scheduler_error)?;
        let messages = messages.into_iter().map(outbox_to_dto).collect();
        Ok(AgentSchedulerOutboxDrainResponse { claimed: summary.claimed, messages })
    }

    async fn command(
        &self,
        project_id: String,
        project_path: AgentSchedulerContext,
        request: AgentSchedulerProjectCommandRequest,
    ) -> Result<AgentSchedulerProjectCommandResponse, ApiError> {
        self.store.initialize_project(&project_path).map_err(map_scheduler_error)?;
        let task_id = task_id_from_api(&request.task_id)?;
        let now_ms = current_timestamp_ms();
        if task_board_write_command(request.command) {
            let dispatch_lock = self.project_dispatch_lock(&project_path);
            let _dispatch_guard = dispatch_lock.lock().await;
            return self
                .apply_task_board_command(&project_id, &project_path, &task_id, request, now_ms)
                .await;
        }
        let task_before = self
            .store
            .load_task(&project_path, &task_id)
            .map_err(map_scheduler_error)?
            .ok_or_else(|| ApiError::not_found("task not found"))?;
        let outcome = self
            .apply_project_command(
                &project_id,
                &project_path,
                &task_before,
                request.command,
                request.max_concurrent,
                now_ms,
            )
            .await?;
        let task_after = self
            .store
            .load_task(&project_path, &task_id)
            .map_err(map_scheduler_error)?
            .ok_or_else(|| ApiError::not_found("task not found"))?;
        let event = append_command_event(
            &self.store,
            &project_path,
            &task_after,
            outcome.as_ref(),
            request.command,
            task_before.status,
            request.reason.as_deref(),
            now_ms,
        )?;
        if request.command == AgentSchedulerCommandKindDto::Cancel
            && phased_subtask_has_closed_status(&task_after)
        {
            self.wake_after_handoff(&project_path)?;
        }
        let task = task_board_task_to_dto(
            &self.store,
            &project_id,
            &project_path,
            task_after,
            outcome.as_ref(),
        )?;
        let event = task_board_event_to_dto(&project_id, event)?;
        Ok(AgentSchedulerProjectCommandResponse {
            accepted: true,
            task: Some(task),
            event: Some(event),
        })
    }

    async fn bulk_command(
        &self,
        project_id: String,
        project_path: AgentSchedulerContext,
        request: AgentSchedulerBulkCommandRequest,
    ) -> Result<AgentSchedulerBulkCommandResponse, ApiError> {
        self.store.initialize_project(&project_path).map_err(map_scheduler_error)?;
        let mut accepted = 0;
        let mut rejected = 0;
        let mut results = Vec::new();
        for command in request.commands {
            match self.command(project_id.clone(), project_path.clone(), command).await {
                Ok(result) => {
                    if result.accepted {
                        accepted += 1;
                    } else {
                        rejected += 1;
                    }
                    results.push(result);
                }
                Err(error) => {
                    tracing::warn!(
                        error = %error,
                        project_id = %project_id,
                        "agent scheduler bulk command item rejected"
                    );
                    rejected += 1;
                    results.push(AgentSchedulerProjectCommandResponse {
                        accepted: false,
                        task: None,
                        event: None,
                    });
                    if request.stop_on_error {
                        break;
                    }
                }
            }
        }
        Ok(AgentSchedulerBulkCommandResponse { accepted, rejected, results })
    }

    async fn task_board_workflow(
        &self,
        project_id: String,
        project_path: AgentSchedulerContext,
    ) -> Result<AgentSchedulerTaskBoardWorkflowResponse, ApiError> {
        self.store.initialize_project(&project_path).map_err(map_scheduler_error)?;
        let workflow =
            self.store.load_task_board_workflow(&project_path).map_err(map_scheduler_error)?;
        Ok(AgentSchedulerTaskBoardWorkflowResponse { project_id: project_id.into(), workflow })
    }

    async fn select_task_board_workflow(
        &self,
        project_id: String,
        context: AgentSchedulerContext,
        request: AgentSchedulerSelectWorkflowRequest,
    ) -> Result<AgentSchedulerTaskBoardWorkflowResponse, ApiError> {
        use task_scheduler::store::tasks::WorkflowSelectionError;

        let dispatch_lock = self.project_dispatch_lock(&context);
        let _dispatch_guard = dispatch_lock.lock().await;
        self.store.initialize_project(&context).map_err(map_scheduler_error)?;
        let workflow = self
            .store
            .select_task_board_workflow(&context, request.workflow_id, request.expected_workflow)
            .await
            .map_err(|error| match error {
                WorkflowSelectionError::Invalid(message) => ApiError::bad_request(message),
                WorkflowSelectionError::NotFound(message) => ApiError::not_found(message),
                WorkflowSelectionError::Conflict(message) => ApiError::conflict(message),
                WorkflowSelectionError::Storage(error) => map_scheduler_error(error),
            })?;
        Ok(AgentSchedulerTaskBoardWorkflowResponse {
            project_id: project_id.into(),
            workflow: Some(workflow),
        })
    }

    async fn update_task_board_workflow_handoff(
        &self,
        project_id: String,
        context: AgentSchedulerContext,
        request: AgentSchedulerUpdateWorkflowHandoffRequest,
    ) -> Result<AgentSchedulerTaskBoardWorkflowResponse, ApiError> {
        let dispatch_lock = self.project_dispatch_lock(&context);
        let _dispatch_guard = dispatch_lock.lock().await;
        self.store.initialize_project(&context).map_err(map_scheduler_error)?;
        let mut workflow = request
            .expected_workflow
            .clone()
            .unwrap_or_else(task_scheduler::lifecycle_bridge::builtin_task_workflow_snapshot);
        let step = workflow
            .steps
            .iter_mut()
            .find(|step| step.status_key == request.status_key)
            .ok_or_else(|| ApiError::not_found("project workflow step not found"))?;
        step.handoff = request.handoff;
        workflow.validate_for_schedule().map_err(ApiError::bad_request)?;
        self.validate_step_handoff(&context, &request.status_key, &workflow).await?;
        let conflict = self
            .store
            .replace_task_board_workflow_handoff(
                &context,
                request.expected_workflow.as_ref(),
                &workflow,
            )
            .map_err(map_scheduler_error)?;
        if let Some(message) = conflict {
            return Err(ApiError::conflict(message));
        }
        Ok(AgentSchedulerTaskBoardWorkflowResponse {
            project_id: project_id.into(),
            workflow: Some(workflow),
        })
    }

    async fn task_labels(
        &self,
        context: AgentSchedulerContext,
    ) -> Result<Vec<AgentSchedulerTaskLabelDto>, ApiError> {
        self.store.initialize_project(&context).map_err(map_scheduler_error)?;
        self.store.load_task_labels(&context).map_err(map_scheduler_error)
    }

    async fn mutate_task_labels(
        &self,
        context: AgentSchedulerContext,
        request: AgentSchedulerTaskLabelMutation,
    ) -> Result<Vec<AgentSchedulerTaskLabelDto>, ApiError> {
        let dispatch_lock = self.project_dispatch_lock(&context);
        let _dispatch_guard = dispatch_lock.lock().await;
        self.store.initialize_project(&context).map_err(map_scheduler_error)?;
        self.store
            .edit_task_labels(&context, |labels| {
                mutate_label_directory(labels, request).map_err(anyhow::Error::new)
            })
            .map_err(|error| error.downcast::<ApiError>().unwrap_or_else(map_scheduler_error))
    }

    async fn task_modules(
        &self,
        context: AgentSchedulerContext,
    ) -> Result<Vec<AgentSchedulerTaskModuleDto>, ApiError> {
        self.store.initialize_project(&context).map_err(map_scheduler_error)?;
        self.store.load_task_modules(&context).map_err(map_scheduler_error)
    }

    async fn mutate_task_modules(
        &self,
        context: AgentSchedulerContext,
        request: AgentSchedulerTaskModuleMutation,
    ) -> Result<Vec<AgentSchedulerTaskModuleDto>, ApiError> {
        let dispatch_lock = self.project_dispatch_lock(&context);
        let _dispatch_guard = dispatch_lock.lock().await;
        self.store.initialize_project(&context).map_err(map_scheduler_error)?;
        self.store
            .edit_task_modules(&context, |modules| {
                mutate_module_directory(modules, request).map_err(anyhow::Error::new)
            })
            .map_err(|error| error.downcast::<ApiError>().unwrap_or_else(map_scheduler_error))
    }

    async fn task_releases(
        &self,
        context: AgentSchedulerContext,
    ) -> Result<AgentSchedulerTaskReleaseCatalog, ApiError> {
        let dispatch_lock = self.project_dispatch_lock(&context);
        let _dispatch_guard = dispatch_lock.lock().await;
        self.store.initialize_project(&context).map_err(map_scheduler_error)?;
        let releases = self.store.load_task_releases(&context).map_err(map_scheduler_error)?;
        let tasks = self
            .store
            .list_tasks(&context, AgentTaskFilter::default())
            .map_err(map_scheduler_error)?;
        Ok(release_catalog(&context, releases, &tasks))
    }

    async fn mutate_task_releases(
        &self,
        context: AgentSchedulerContext,
        request: AgentSchedulerTaskReleaseMutation,
    ) -> Result<AgentSchedulerTaskReleaseCatalog, ApiError> {
        let dispatch_lock = self.project_dispatch_lock(&context);
        let _dispatch_guard = dispatch_lock.lock().await;
        self.store.initialize_project(&context).map_err(map_scheduler_error)?;
        let tasks = self
            .store
            .list_tasks(&context, AgentTaskFilter::default())
            .map_err(map_scheduler_error)?;
        let releases = self
            .store
            .edit_task_releases(&context, |releases| {
                mutate_release_directory(releases, request).map_err(anyhow::Error::new)
            })
            .map_err(|error| error.downcast::<ApiError>().unwrap_or_else(map_scheduler_error))?;
        Ok(release_catalog(&context, releases, &tasks))
    }

    async fn task_properties(
        &self,
        context: AgentSchedulerContext,
    ) -> Result<Vec<AgentSchedulerTaskPropertyDto>, ApiError> {
        self.store.initialize_project(&context).map_err(map_scheduler_error)?;
        self.store.load_task_properties(&context).map_err(map_scheduler_error)
    }

    async fn mutate_task_properties(
        &self,
        context: AgentSchedulerContext,
        request: AgentSchedulerTaskPropertyMutation,
    ) -> Result<Vec<AgentSchedulerTaskPropertyDto>, ApiError> {
        let dispatch_lock = self.project_dispatch_lock(&context);
        let _dispatch_guard = dispatch_lock.lock().await;
        self.store.initialize_project(&context).map_err(map_scheduler_error)?;
        self.store
            .edit_task_properties(&context, |properties| {
                mutate_property_directory(properties, request).map_err(anyhow::Error::new)
            })
            .map_err(|error| error.downcast::<ApiError>().unwrap_or_else(map_scheduler_error))
    }

    async fn project_progress_history(
        &self,
        context: AgentSchedulerContext,
        utc_offset_minutes: i16,
    ) -> Result<vw_api_agent_scheduler::AgentSchedulerProjectProgressHistory, ApiError> {
        let dispatch_lock = self.project_dispatch_lock(&context);
        let _dispatch_guard = dispatch_lock.lock().await;
        super::project_progress::load(&self.store, &context, utc_offset_minutes)
            .map_err(map_scheduler_error)
    }

    async fn project_activity(
        &self,
        context: AgentSchedulerContext,
        before: Option<vw_api_agent_scheduler::AgentSchedulerProjectActivityCursor>,
        limit: usize,
    ) -> Result<vw_api_agent_scheduler::AgentSchedulerProjectActivityPage, ApiError> {
        let limit = limit.clamp(1, 100);
        let mut entries = self
            .store
            .list_project_activity(&context, before.as_ref(), (limit + 1) as i64)
            .map_err(map_scheduler_error)?;
        let next_cursor = if entries.len() > limit {
            entries.truncate(limit);
            entries.last().map(|entry| entry.cursor.clone())
        } else {
            None
        };
        Ok(vw_api_agent_scheduler::AgentSchedulerProjectActivityPage { entries, next_cursor })
    }

    async fn task_board_status(
        &self,
        project_id: String,
        project_path: AgentSchedulerContext,
    ) -> Result<AgentSchedulerTaskBoardStatusResponse, ApiError> {
        let dispatch_lock = self.project_dispatch_lock(&project_path);
        let _dispatch_guard = dispatch_lock.lock().await;
        self.store.initialize_project(&project_path).map_err(map_scheduler_error)?;
        let workflow =
            load_dispatch_workflow(&self.store, &project_path).map_err(map_scheduler_error)?;
        let readiness = DispatchReadinessSnapshot::load(&self.store, &project_path)
            .map_err(map_scheduler_error)?;
        let (archived, active): (Vec<_>, Vec<_>) = self
            .store
            .list_task_board_tasks(&project_path, AgentTaskFilter::default())
            .map_err(map_scheduler_error)?
            .into_iter()
            .partition(task_is_archived);
        let tasks = active
            .into_iter()
            .map(|task| {
                let status_key = task_scheduler::task_board::task_board_status_key(&task);
                let run = self
                    .store
                    .load_latest_run_for_task(&project_path, &task.id)
                    .map_err(map_scheduler_error)?;
                let blocker = if task.kind == AgentTaskKind::Finite
                    && matches!(
                        task.status,
                        AgentTaskStatus::Draft | AgentTaskStatus::Queued | AgentTaskStatus::Blocked
                    ) {
                    readiness.blocker_for(&task).map_err(map_scheduler_error)?
                } else {
                    None
                };
                let mut dto = task_board_task_to_dto(
                    &self.store,
                    &project_id,
                    &project_path,
                    task,
                    run.as_ref(),
                )?;
                dto.read_model.dispatch_blocker = blocker.map(dispatch_blocker_to_dto);
                if let Some(status) =
                    workflow.statuses.iter().find(|status| status.key == status_key)
                {
                    if dto.read_model.stage_id.as_deref() == Some(dto.status_key.as_str()) {
                        dto.read_model.stage_id = Some(status_key.clone());
                    }
                    dto.status_key = status_key;
                    dto.read_model.workflow_id = Some(workflow.id.clone());
                    dto.read_model.status_label = Some(status.label.clone());
                    dto.read_model.status_category = Some(status.category);
                }
                Ok(dto)
            })
            .collect::<Result<Vec<_>, ApiError>>()?;
        let has_cancelled_tasks = tasks.is_empty()
            && self
                .store
                .list_tasks(
                    &project_path,
                    AgentTaskFilter {
                        status: Some(AgentTaskStatus::Cancelled),
                        ..Default::default()
                    },
                )
                .map_err(map_scheduler_error)?
                .iter()
                .any(|task| {
                    !task_is_archived(task)
                        && bool_field(&task.metadata, "task_board.deleted") != Some(true)
                });
        let archived_tasks = archived
            .into_iter()
            .map(|task| task_board_task_to_dto(&self.store, &project_id, &project_path, task, None))
            .collect::<Result<Vec<_>, ApiError>>()?;
        Ok(AgentSchedulerTaskBoardStatusResponse {
            project_id: project_id.into(),
            read_model: AgentSchedulerTaskBoardSnapshotReadModelDto {
                viewer_id: Some(project_path.scope().project_scope().user_id().as_ref().to_owned()),
                project_progress: Some(task_board_project_progress(&tasks, has_cancelled_tasks)),
                archived_tasks,
                workflow: Some(workflow),
                labels: self.store.load_task_labels(&project_path).map_err(map_scheduler_error)?,
                releases: self
                    .store
                    .load_task_releases(&project_path)
                    .map_err(map_scheduler_error)?,
                modules: self
                    .store
                    .load_task_modules(&project_path)
                    .map_err(map_scheduler_error)?,
                properties: self
                    .store
                    .load_task_properties(&project_path)
                    .map_err(map_scheduler_error)?,
            },
            tasks,
        })
    }

    async fn task_graph(
        &self,
        project_id: String,
        project_path: AgentSchedulerContext,
    ) -> Result<AgentSchedulerTaskGraphResponse, ApiError> {
        self.task_graph_snapshot(project_id, &project_path)
    }

    async fn replace_task_graph(
        &self,
        project_id: String,
        project_path: AgentSchedulerContext,
        request: AgentSchedulerReplaceTaskGraphRequest,
    ) -> Result<AgentSchedulerTaskGraphResponse, ApiError> {
        self.store.initialize_project(&project_path).map_err(map_scheduler_error)?;
        let dependencies = request
            .edges
            .into_iter()
            .map(|edge| {
                Ok(AgentTaskDependency::new(
                    TaskId::new(edge.predecessor_task_id).map_err(map_bad_request)?,
                    TaskId::new(edge.successor_task_id).map_err(map_bad_request)?,
                ))
            })
            .collect::<Result<Vec<_>, ApiError>>()?;
        self.store
            .replace_task_dependencies(&project_path, dependencies)
            .map_err(map_bad_request)?;
        self.task_graph_snapshot(project_id, &project_path)
    }

    async fn update_task_metadata(
        &self,
        project_id: String,
        project_path: AgentSchedulerContext,
        task_id: String,
        request: AgentSchedulerTaskMetadataUpdateRequest,
    ) -> Result<AgentSchedulerTaskMetadataUpdateResponse, ApiError> {
        let dispatch_lock = self.project_dispatch_lock(&project_path);
        let _dispatch_guard = dispatch_lock.lock().await;
        self.store.initialize_project(&project_path).map_err(map_scheduler_error)?;
        let task_id = TaskId::new(task_id).map_err(map_bad_request)?;
        if let Some(key) = request.patch.status_key.as_deref() {
            let workflow =
                load_dispatch_workflow(&self.store, &project_path).map_err(map_scheduler_error)?;
            self.validate_task_step_entry(&project_path, &task_id, key, &workflow, None).await?;
        }
        let outcome = AgentTaskBoardService::new(&self.store)
            .update_metadata(
                &project_path,
                &task_id,
                request.patch,
                request.reason.as_deref(),
                current_timestamp_ms(),
            )
            .map_err(map_task_board_error)?
            .ok_or_else(|| ApiError::not_found("task not found"))?;
        if (outcome.task.status == AgentTaskStatus::Queued && !task_is_archived(&outcome.task))
            || phased_subtask_has_closed_status(&outcome.task)
        {
            self.wake_after_handoff(&project_path)?;
        }
        let task = task_board_task_to_dto_with_latest_run(
            &self.store,
            &project_id,
            &project_path,
            outcome.task,
        )?;
        let event = task_board_event_to_dto(&project_id, outcome.event)?;
        Ok(AgentSchedulerTaskMetadataUpdateResponse { task, event: Some(event) })
    }

    async fn work_logs(
        &self,
        context: AgentSchedulerContext,
        query: AgentSchedulerWorkLogsQuery,
    ) -> Result<AgentSchedulerWorkLogsResponse, ApiError> {
        const DAY_MS: i64 = 24 * 60 * 60 * 1000;
        let range_ms = query.end_ms.0.saturating_sub(query.start_ms.0);
        let summary_ms = query.summary_end_ms.0.saturating_sub(query.summary_start_ms.0);
        if !(1..=8 * DAY_MS).contains(&range_ms)
            || !(1..=63 * DAY_MS).contains(&summary_ms)
            || query.summary_start_ms > query.start_ms
            || query.summary_end_ms < query.end_ms
            || query.summary_split_ms.is_some_and(|split| {
                split <= query.summary_start_ms || split >= query.summary_end_ms
            })
        {
            return Err(ApiError::bad_request("invalid work log date range"));
        }

        let logs = self
            .store
            .list_work_logs(
                &context,
                query.summary_start_ms,
                query.summary_end_ms,
                query.include_ai,
            )
            .map_err(map_scheduler_error)?;
        let mut response = AgentSchedulerWorkLogsResponse::default();
        for mut entry in logs {
            let started_at = entry.log.started_at_ms;
            let seconds = entry.log.spent_seconds();
            if query.summary_split_ms.is_some_and(|split| started_at >= split) {
                response.summary_after_split_seconds =
                    response.summary_after_split_seconds.saturating_add(seconds);
            } else {
                response.summary_seconds = response.summary_seconds.saturating_add(seconds);
            }
            if started_at >= query.start_ms && started_at < query.end_ms {
                entry.log.can_manage = entry.log.agent_run_id.is_none();
                response.entries.push(entry);
            }
        }
        response.entries.sort_unstable_by(|a, b| {
            (a.log.started_at_ms, &a.task_id, &a.log.id).cmp(&(
                b.log.started_at_ms,
                &b.task_id,
                &b.log.id,
            ))
        });
        Ok(response)
    }

    async fn task_detail(
        &self,
        context: AgentSchedulerContext,
        task_id: String,
    ) -> Result<AgentSchedulerTaskDetailDto, ApiError> {
        let id = TaskId::new(task_id).map_err(map_bad_request)?;
        let lock = self.project_dispatch_lock(&context);
        let _guard = lock.lock().await;
        let mut detail = AgentTaskBoardService::new(&self.store)
            .task_detail(&context, &id)
            .map_err(map_scheduler_error)?
            .ok_or_else(|| ApiError::not_found("task not found"))?;
        self.reply_queues.project(&context, &id, &mut detail);
        Ok(detail)
    }

    async fn can_read_task_session(
        &self,
        context: &AgentSchedulerContext,
        task_id: String,
        session_id: &str,
    ) -> Result<bool, ApiError> {
        use vw_api_chat::chat::{SCHEDULER_EXECUTION_SESSION_PREFIX, TASK_REPLY_SESSION_PREFIX};

        let task_id = TaskId::new(task_id).map_err(map_bad_request)?;
        if session_id.starts_with(TASK_REPLY_SESSION_PREFIX) {
            let user = context.scope().project_scope().user_id().as_ref();
            let detail = AgentTaskBoardService::new(&self.store)
                .task_detail(context, &task_id)
                .map_err(map_scheduler_error)?;
            return Ok(detail.is_some_and(|detail| {
                detail.collaboration.comments.iter().any(|comment| {
                    !comment.deleted
                        && comment.author == user
                        && comment
                            .agent_turn
                            .as_ref()
                            .is_some_and(|turn| turn.session_id == session_id)
                })
            }));
        }
        let prefix = format!("{SCHEDULER_EXECUTION_SESSION_PREFIX}{}-", task_id.as_str());
        let Some(run_id) =
            session_id.strip_prefix(&prefix).filter(|id| id.starts_with("local-run-"))
        else {
            return Ok(false);
        };
        let run_id = RunId::new(run_id).map_err(map_bad_request)?;
        let run = self.store.load_run(context, &run_id).map_err(map_scheduler_error)?;
        Ok(run.is_some_and(|run| run.task_id == task_id))
    }

    async fn reply_target(
        &self,
        context: AgentSchedulerContext,
        task_id: String,
        agent: Option<String>,
    ) -> Result<vw_api_agent_scheduler::AgentSchedulerTaskReplyTarget, ApiError> {
        let id = TaskId::new(task_id).map_err(map_bad_request)?;
        let lock = self.project_dispatch_lock(&context);
        let _guard = lock.lock().await;
        self.resolve_reply_target(&context, &id, agent).await
    }

    async fn change_task_detail(
        &self,
        context: AgentSchedulerContext,
        task_id: String,
        change: AgentSchedulerTaskDetailChange,
    ) -> Result<AgentSchedulerTaskDetailDto, ApiError> {
        let id = TaskId::new(task_id).map_err(map_bad_request)?;
        let lock = self.project_dispatch_lock(&context);
        let _guard = lock.lock().await;
        let phase_changed = match &change {
            AgentSchedulerTaskDetailChange::SetSubtaskPhase { .. } => true,
            AgentSchedulerTaskDetailChange::SetParent { .. } => {
                self.store.load_task(&context, &id).map_err(map_scheduler_error)?.is_some_and(
                    |task| {
                        task_scheduler::task_board::detail::subtask_phase(&task.metadata).is_some()
                    },
                )
            }
            _ => false,
        };
        let detail = self.save_detail_change(context.clone(), id, change).await?;
        if phase_changed {
            self.wake_after_handoff(&context)?;
        }
        Ok(detail)
    }

    async fn copy_task(
        &self,
        context: AgentSchedulerContext,
        task_id: String,
        request: AgentSchedulerCopyTaskRequest,
    ) -> Result<AgentSchedulerCopyTaskResponse, ApiError> {
        let id = TaskId::new(task_id).map_err(map_bad_request)?;
        let request_id = uuid::Uuid::parse_str(&request.request_id)
            .map_err(|_| ApiError::bad_request("invalid task copy request id"))?;
        let lock = self.project_dispatch_lock(&context);
        let _guard = lock.lock().await;
        let workflow =
            load_dispatch_workflow(&self.store, &context).map_err(map_scheduler_error)?;
        self.validate_step_handoff(&context, &workflow.initial_status_key, &workflow).await?;
        let (tasks, created) = self
            .store
            .copy_task_tree(&context, &id, request_id, &workflow, current_timestamp_ms())
            .map_err(|error| {
                if error.is::<TaskBoardCreateInputError>() {
                    map_bad_request(error)
                } else {
                    map_scheduler_error(error)
                }
            })?
            .ok_or_else(|| ApiError::not_found("task not found"))?;
        let task_id = tasks[0].id.as_str().to_owned();
        let wake = created && tasks.iter().any(|task| task.status == AgentTaskStatus::Queued);
        let project_id = context.scope().project_scope().project_id().as_ref();
        let tasks = tasks
            .into_iter()
            .map(|task| task_board_task_to_dto(&self.store, project_id, &context, task, None))
            .collect::<Result<Vec<_>, _>>()?;
        if wake {
            self.wake_after_handoff(&context)?;
        }
        Ok(AgentSchedulerCopyTaskResponse { task_id, tasks })
    }

    async fn change_subtasks(
        &self,
        context: AgentSchedulerContext,
        parent_id: String,
        request: AgentSchedulerSubtaskBatchRequest,
    ) -> Result<AgentSchedulerSubtaskBatchResponse, ApiError> {
        use AgentSchedulerSubtaskChange as Change;

        let parent_id = TaskId::new(parent_id).map_err(map_bad_request)?;
        let mut ids = request
            .task_ids
            .into_iter()
            .map(TaskId::new)
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_bad_request)?;
        ids.sort_unstable_by(|left, right| left.as_str().cmp(right.as_str()));
        ids.dedup();
        if let Change::Parent { parent_task_id: Some(target) } = &request.change {
            let target = TaskId::new(target.clone()).map_err(map_bad_request)?;
            if ids.contains(&target) {
                return Err(ApiError::bad_request("a selected task cannot be the new parent"));
            }
        }
        let lock = self.project_dispatch_lock(&context);
        let _guard = lock.lock().await;
        let Some(parent) =
            self.store.load_task(&context, &parent_id).map_err(map_scheduler_error)?
        else {
            return Err(ApiError::not_found("parent task not found"));
        };
        if parent.status == AgentTaskStatus::Archived
            || ["task_board.deleted", "task_board.archived"].into_iter().any(|key| {
                parent.metadata.get(key).and_then(serde_json::Value::as_bool) == Some(true)
            })
        {
            return Err(ApiError::bad_request("parent task is no longer editable"));
        }
        let service = AgentTaskBoardService::new(&self.store);
        let status_entry = if let Change::Status { status_key } = &request.change {
            let workflow =
                load_dispatch_workflow(&self.store, &context).map_err(map_scheduler_error)?;
            let key = status_key.trim();
            let bridge = task_scheduler::lifecycle_bridge::LifecycleBridge::new(&workflow);
            bridge.status(key).map_err(map_bad_request)?;
            let step = bridge.step(key).map_err(map_bad_request)?;
            if matches!(&step.handoff, vw_api_task::TaskPoolWorkflowStepHandoffDto::Agent { .. }) {
                Some((key, workflow))
            } else {
                self.validate_step_handoff(&context, key, &workflow).await?;
                None
            }
        } else {
            None
        };
        let mut result =
            AgentSchedulerSubtaskBatchResponse { updated: Vec::new(), failed: Default::default() };
        let mut wake = false;
        for id in ids {
            if let Some((status_key, workflow)) = &status_entry
                && let Err(error) = self
                    .validate_task_step_entry(&context, &id, status_key, workflow, Some(&parent_id))
                    .await
            {
                result.failed.insert(id.as_str().to_owned(), error.message);
                continue;
            }
            let now = current_timestamp_ms();
            let outcome = (|| -> Result<(), ApiError> {
                let outcome = match &request.change {
                    Change::Status { status_key } => service.move_task_checked(
                        &context,
                        &id,
                        vw_api_agent_scheduler::AgentSchedulerMoveTaskPayloadDto {
                            from_status_key: None,
                            to_status_key: status_key.clone(),
                            to_status: None,
                            order_no: None,
                        },
                        None,
                        now,
                        Some(&parent_id),
                    ),
                    Change::Archive => {
                        service.archive_task_checked(&context, &id, None, now, Some(&parent_id))
                    }
                    Change::Restore => service.restore_task_checked(
                        &context,
                        &id,
                        None,
                        now,
                        true,
                        Some(&parent_id),
                    ),
                    Change::Delete => {
                        service.soft_delete_task_checked(&context, &id, None, now, Some(&parent_id))
                    }
                    change => {
                        wake |= service
                            .change_subtask(&context, &parent_id, &id, change.clone(), now)
                            .map_err(map_task_board_error)?;
                        return Ok(());
                    }
                }
                .map_err(map_task_board_error)?
                .ok_or_else(|| ApiError::not_found("task not found"))?;
                wake |= (matches!(request.change, Change::Status { .. } | Change::Restore)
                    && outcome.task.status == AgentTaskStatus::Queued)
                    || phased_subtask_has_closed_status(&outcome.task);
                Ok(())
            })();
            match outcome {
                Ok(()) => result.updated.push(id.as_str().to_owned()),
                Err(ApiError { message, .. }) => {
                    result.failed.insert(id.as_str().to_owned(), message);
                }
            }
        }
        if wake {
            self.wake_after_handoff(&context)?;
        }
        Ok(result)
    }

    async fn upload_task_attachment(
        &self,
        context: AgentSchedulerContext,
        task_id: String,
        name: String,
        content: axum::body::Bytes,
    ) -> Result<AgentSchedulerTaskAttachmentDto, ApiError> {
        let task_id = TaskId::new(task_id).map_err(map_bad_request)?;
        if !valid_task_attachment_name(&name) {
            return Err(ApiError::bad_request("invalid attachment filename"));
        }
        if content.len() > MAX_TASK_ATTACHMENT_BYTES {
            return Err(ApiError::bad_request("task attachments may be at most 8 MiB"));
        }
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            let attachment = AgentSchedulerTaskAttachmentDto {
                id: uuid::Uuid::new_v4().to_string(),
                name,
                size_bytes: content.len() as i64,
            };
            let added = store
                .write_task_attachment(
                    &context,
                    &task_id,
                    &attachment,
                    &content,
                    current_timestamp_ms(),
                )
                .map_err(map_scheduler_error)?;
            if !added {
                return Err(ApiError::bad_request(format!(
                    "task must be active and have fewer than {MAX_TASK_ATTACHMENTS} attachments"
                )));
            }
            Ok(attachment)
        })
        .await
        .map_err(|_| ApiError::internal("task attachment upload failed"))?
    }

    async fn download_task_attachment(
        &self,
        context: AgentSchedulerContext,
        task_id: String,
        attachment_id: String,
    ) -> Result<Vec<u8>, ApiError> {
        let task_id = TaskId::new(task_id).map_err(map_bad_request)?;
        let attachment_id = uuid::Uuid::parse_str(&attachment_id)
            .map_err(|_| ApiError::not_found("task attachment not found"))?;
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            store
                .read_task_attachment(&context, &task_id, &attachment_id.to_string())
                .map_err(map_scheduler_error)?
                .ok_or_else(|| ApiError::not_found("task attachment not found"))
        })
        .await
        .map_err(|_| ApiError::internal("task attachment download failed"))?
    }

    async fn import_legacy_tasks(
        &self,
        project_id: String,
        project_path: AgentSchedulerContext,
        request: AgentSchedulerLegacyImportRequest,
    ) -> Result<AgentSchedulerLegacyImportResponse, ApiError> {
        let dispatch_lock = self.project_dispatch_lock(&project_path);
        let _dispatch_guard = dispatch_lock.lock().await;
        self.store.initialize_project(&project_path).map_err(map_scheduler_error)?;
        let outcome = AgentTaskBoardService::new(&self.store)
            .import_legacy_tasks(
                &project_path,
                request.workflow,
                request.tasks,
                request.dry_run,
                current_timestamp_ms(),
            )
            .map_err(map_task_board_error)?;
        let tasks = outcome
            .tasks
            .into_iter()
            .map(|task| {
                task_board_task_to_dto_with_latest_run(
                    &self.store,
                    &project_id,
                    &project_path,
                    task,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let events = outcome
            .events
            .into_iter()
            .map(|event| task_board_event_to_dto(&project_id, event))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(AgentSchedulerLegacyImportResponse {
            imported: outcome.imported,
            skipped: outcome.skipped,
            tasks,
            events,
        })
    }

    async fn task_logs(
        &self,
        project_path: AgentSchedulerContext,
        task_id: String,
    ) -> Result<AgentSchedulerTaskLogsResponse, ApiError> {
        let task_id = TaskId::new(task_id).map_err(map_bad_request)?;
        let stored_logs =
            self.store.list_task_logs(&project_path, &task_id).map_err(map_scheduler_error)?;
        let mut run_traces = HashMap::<_, ExecutionTrace>::new();
        for log in &stored_logs {
            if let Some(run_id) = &log.run_id
                && run_id.as_str().starts_with("local-run-")
            {
                run_traces.entry(run_id.clone()).or_default().record(log);
            }
        }
        let mut directories = std::collections::HashMap::new();
        if !run_traces.is_empty() {
            for artifact in self
                .store
                .list_task_artifacts_by_kind(&project_path, &task_id, Some("execution_workspace"))
                .map_err(map_scheduler_error)?
            {
                if let (Some(run_id), Some(path)) = (artifact.run_id, artifact.path) {
                    directories.insert(run_id, path);
                }
            }
        }
        let mut executions = Vec::with_capacity(run_traces.len());
        for (run_id, mut trace) in run_traces {
            let Some(run) =
                self.store.load_run(&project_path, &run_id).map_err(map_scheduler_error)?
            else {
                continue;
            };
            let directory = directories.remove(&run_id);
            let stage = match run.status {
                AgentRunStatus::Leased => "planning",
                AgentRunStatus::Running if directory.is_none() => "planning",
                status => run_stage_from_run_status(status).unwrap_or_default(),
            };
            let started_at_ms =
                run.started_at_ms.or(run.lease_acquired_at_ms).unwrap_or(TimestampMs(0));
            let finished_at = match run.status {
                AgentRunStatus::Succeeded | AgentRunStatus::Failed => trace.finished_at,
                _ => run.finished_at_ms,
            };
            executions.push(AgentSchedulerTaskExecutionDto {
                run_id: run_id.as_str().to_owned(),
                session_id: task_scheduler::runner::gateway_request::gateway_execution_session_id(
                    &task_id, &run_id,
                ),
                directory,
                stage: stage.to_owned(),
                started_at_ms,
                model: trace.model.take(),
                agent_binding: None,
                duration_ms: finished_at.and_then(|end| elapsed_ms(started_at_ms, end)),
                steps: trace.into_steps(),
            });
        }
        if !executions.is_empty() {
            let session_ids = executions.iter().map(|run| run.session_id.clone()).collect();
            match H::load_execution_agent_identities(&project_path, session_ids).await {
                Ok(identities) => {
                    for (run, identity) in executions.iter_mut().zip(identities) {
                        run.agent_binding = identity;
                    }
                }
                Err(_) => tracing::warn!(
                    task_id = task_id.as_str(),
                    "could not load task execution agent identities"
                ),
            }
        }
        executions.sort_by(|a, b| {
            b.started_at_ms.0.cmp(&a.started_at_ms.0).then_with(|| b.run_id.cmp(&a.run_id))
        });
        let mut previous_change = None;
        let logs = stored_logs
            .into_iter()
            .filter(|log| {
                !log.run_id.as_ref().is_some_and(|run| run.as_str().starts_with("local-run-"))
                    || log.title_change.is_some()
                    || log.field_changes.is_some()
                    || matches!(
                        (log.from_status_key.as_deref(), log.to_status_key.as_deref()),
                        (Some(from), Some(to)) if from != to
                            && (log.from_status.map(AgentTaskStatus::as_str) != Some(from)
                                || log.to_status.map(AgentTaskStatus::as_str) != Some(to))
                    )
            })
            .filter(|log| {
                !(log.run_id.is_some() && log.message.starts_with("gateway stream output: "))
            })
            .filter(|log| {
                let follows_change = log
                    .seq_no
                    .checked_sub(1)
                    .is_some_and(|seq_no| previous_change == Some((seq_no, log.timestamp_ms)));
                let has_change = log.title_change.is_some() || log.field_changes.is_some();
                previous_change = has_change.then_some((log.seq_no, log.timestamp_ms));

                !(follows_change
                    && !has_change
                    && log.run_id.is_none()
                    && log.from_status.is_none()
                    && log.to_status.is_some()
                    && log.from_status_key.is_some()
                    && log.from_status_key == log.to_status_key)
            })
            .map(task_log_to_dto)
            .filter(|log| {
                log.message != "accepted agent scheduler task board command update_metadata"
                    || log.from_status_key != log.to_status_key
            })
            .collect();
        Ok(AgentSchedulerTaskLogsResponse { task_id: task_id.as_str().into(), logs, executions })
    }

    async fn task_artifacts(
        &self,
        project_path: AgentSchedulerContext,
        task_id: String,
    ) -> Result<AgentSchedulerTaskArtifactsResponse, ApiError> {
        let task_id = TaskId::new(task_id).map_err(map_bad_request)?;
        let artifacts = self
            .store
            .list_task_artifacts(&project_path, &task_id)
            .map_err(map_scheduler_error)?
            .into_iter()
            .map(task_artifact_to_dto)
            .collect();
        Ok(AgentSchedulerTaskArtifactsResponse { task_id: task_id.as_str().into(), artifacts })
    }

    async fn task_board_events(
        &self,
        project_id: String,
        project_path: AgentSchedulerContext,
        query: AgentSchedulerProjectEventsQuery,
    ) -> Result<AgentSchedulerTaskBoardEventsResponse, ApiError> {
        let limit = query.limit.unwrap_or(DEFAULT_EVENT_LIMIT).min(MAX_EVENT_LIMIT);
        let events = self
            .store
            .list_events_after(&project_path, query.after_cursor, limit)
            .map_err(map_scheduler_error)?;
        let cursor = events.last().map_or(query.after_cursor.unwrap_or(0), |event| event.cursor);
        let events = events
            .into_iter()
            .map(|event| task_board_event_to_dto(&project_id, event))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(AgentSchedulerTaskBoardEventsResponse { cursor, events })
    }

    async fn wake_project(
        &self,
        project_id: String,
        project_path: AgentSchedulerContext,
        request: AgentSchedulerProjectWakeRequest,
    ) -> Result<AgentSchedulerProjectWakeResponse, ApiError> {
        self.store.initialize_project(&project_path).map_err(map_scheduler_error)?;
        {
            let dispatch_lock = self.project_dispatch_lock(&project_path);
            let _dispatch_guard = dispatch_lock.lock().await;
            if let Err(error) =
                RecoveryEngine::new(&self.store).reconcile_once(&project_path, request.now_ms).await
            {
                tracing::warn!(%error, "scheduler periodic recovery failed");
            }
            if self.automatic_dispatch_enabled(&project_path).await? {
                self.apply_policy_tick(
                    Some(project_id.as_str()),
                    &project_path,
                    request.now_ms,
                    request.auto_promote_pool_tasks,
                )
                .await?;
            }
        }
        let runs = self
            .fill_project_slots(
                &project_path,
                request.now_ms,
                normalize_project_wake_max_concurrent(request.max_concurrent),
            )
            .await?;
        self.notify_dispatch();
        Ok(project_wake_response(runs))
    }

    async fn drain_project_outbox(
        &self,
        project_path: AgentSchedulerContext,
        request: AgentSchedulerProjectOutboxDrainRequest,
    ) -> Result<AgentSchedulerProjectOutboxDrainResponse, ApiError> {
        let limit = request.limit.unwrap_or(DEFAULT_OUTBOX_DRAIN_LIMIT).min(MAX_OUTBOX_DRAIN_LIMIT);
        tracing::info!(
            project_path = %project_path.storage_project_path().display(),
            now_ms = request.now_ms.0,
            limit,
            "agent scheduler project outbox drain requested"
        );
        let dispatch_adapter = LocalOnlyDispatchAdapter;
        let dispatcher = OutboxDispatcher::new(&self.store, &dispatch_adapter);
        let (summary, messages) = dispatcher
            .drain_messages_once(&project_path, request.now_ms, limit)
            .await
            .map_err(map_scheduler_error)?;
        tracing::info!(
            project_path = %project_path.storage_project_path().display(),
            claimed = summary.claimed,
            delivered = summary.delivered,
            failed = summary.failed,
            "agent scheduler project outbox drain finished"
        );
        let messages = messages.into_iter().map(outbox_to_dto).collect();
        Ok(AgentSchedulerProjectOutboxDrainResponse { claimed: summary.claimed, messages })
    }
}

fn mutate_label_directory(
    labels: &mut Vec<AgentSchedulerTaskLabelDto>,
    request: AgentSchedulerTaskLabelMutation,
) -> Result<(), ApiError> {
    use AgentSchedulerTaskLabelMutation::{Archive, Create, Update};

    let (id, name, color, description) = match request {
        Create { name, color, description } => (None, Some(name), Some(color), Some(description)),
        Update { id, name, color, description } => (Some(id), name, color, description),
        Archive { id } => {
            let label = labels
                .iter_mut()
                .find(|label| label.id == id)
                .ok_or_else(|| ApiError::not_found("task label not found"))?;
            label.archived = true;
            return Ok(());
        }
    };
    let name = name.as_deref().map(str::trim);
    if let Some(name) = name {
        if name.is_empty() {
            return Err(ApiError::bad_request("task label name must not be empty"));
        }
        let normalized = name.to_lowercase();
        if labels
            .iter()
            .any(|label| Some(&label.id) != id.as_ref() && label.name.to_lowercase() == normalized)
        {
            return Err(ApiError::conflict("task label name already exists"));
        }
    }
    let color = color.map(|color| validate_catalog_color(color, "task label")).transpose()?;
    let description = description.map(|text| text.trim().to_owned());
    if let Some(id) = id {
        let label = labels
            .iter_mut()
            .find(|label| label.id == id)
            .ok_or_else(|| ApiError::not_found("task label not found"))?;
        if let Some(name) = name {
            label.name = name.to_owned();
        }
        if let Some(color) = color {
            label.color = color;
        }
        if let Some(description) = description {
            label.description = description;
        }
    } else if let (Some(name), Some(color)) = (name, color) {
        labels.push(AgentSchedulerTaskLabelDto {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.to_owned(),
            color,
            description: description.unwrap_or_default(),
            archived: false,
        });
    }
    Ok(())
}

fn mutate_module_directory(
    modules: &mut Vec<AgentSchedulerTaskModuleDto>,
    request: AgentSchedulerTaskModuleMutation,
) -> Result<(), ApiError> {
    use AgentSchedulerTaskModuleMutation::{Archive, Create, Update};

    let (id, name, color, description, owner) = match request {
        Create { name, color, description, owner } => (None, name, color, description, owner),
        Update { id, name, color, description, owner } => {
            (Some(id), name, color, description, owner)
        }
        Archive { id } => {
            find_module(modules, &id)?.definition.archived = true;
            return Ok(());
        }
    };
    let name = name.trim();
    if name.is_empty() {
        return Err(ApiError::bad_request("task module name must not be empty"));
    }
    let normalized = name.to_lowercase();
    if modules.iter().any(|module| {
        Some(&module.definition.id) != id.as_ref()
            && module.definition.name.to_lowercase() == normalized
    }) {
        return Err(ApiError::conflict("task module name already exists"));
    }
    let color = validate_catalog_color(color, "task module")?;
    let owner = owner
        .as_deref()
        .map(task_scheduler::task_board::detail::validate_assignee)
        .transpose()
        .map_err(|error| ApiError::bad_request(error.to_string()))?
        .filter(|owner| !owner.is_empty())
        .map(str::to_owned);
    let description = description.trim().to_owned();
    if let Some(id) = id {
        let module = find_module(modules, &id)?;
        module.definition.name = name.to_owned();
        module.definition.color = color;
        module.definition.description = description;
        module.owner = owner;
    } else {
        modules.push(AgentSchedulerTaskModuleDto {
            definition: AgentSchedulerTaskLabelDto {
                id: uuid::Uuid::new_v4().to_string(),
                name: name.to_owned(),
                color,
                description,
                archived: false,
            },
            owner,
        });
    }
    Ok(())
}

fn find_module<'a>(
    modules: &'a mut [AgentSchedulerTaskModuleDto],
    id: &str,
) -> Result<&'a mut AgentSchedulerTaskModuleDto, ApiError> {
    modules
        .iter_mut()
        .find(|module| module.definition.id == id)
        .ok_or_else(|| ApiError::not_found("task module not found"))
}

fn release_catalog(
    context: &AgentSchedulerContext,
    releases: Vec<AgentSchedulerTaskReleaseDto>,
    tasks: &[StoredAgentTask],
) -> AgentSchedulerTaskReleaseCatalog {
    use AgentTaskStatus as Status;
    use vw_api_task::TaskPoolWorkflowStatusCategoryDto as Category;

    let mut owners =
        BTreeSet::from([context.scope().project_scope().user_id().as_ref().to_owned()]);
    owners.extend(releases.iter().filter_map(|release| release.owner.clone()));
    let mut progress = releases
        .iter()
        .map(|release| {
            (release.definition.id.clone(), AgentSchedulerTaskReleaseProgress::default())
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    for task in tasks {
        if bool_field(&task.metadata, "task_board.deleted") == Some(true) {
            continue;
        }
        for key in ["assignee", task_scheduler::task_board::detail::CREATOR_KEY] {
            owners
                .extend(string_field(&task.metadata, key).filter(|owner| !owner.trim().is_empty()));
        }
        let Some(ids) = task.metadata.get(TASK_RELEASE_IDS_METADATA_KEY).and_then(Value::as_array)
        else {
            continue;
        };
        let status = if task.status == Status::Archived {
            task.metadata
                .get("task_board.previous_agent_status")
                .and_then(Value::as_str)
                .and_then(|status| Status::parse(status).ok())
                .unwrap_or(task.status)
        } else {
            task.status
        };
        let category =
            task_board_status_category_from_metadata(&task.metadata).unwrap_or(match status {
                Status::Completed => Category::Done,
                Status::Cancelled | Status::Archived => Category::Closed,
                Status::Draft | Status::Queued => Category::Unstarted,
                _ => Category::Started,
            });
        for id in ids.iter().filter_map(Value::as_str) {
            if let Some(progress) = progress.get_mut(id) {
                match category {
                    Category::Unstarted => progress.unstarted += 1,
                    Category::Started => progress.started += 1,
                    Category::Done => progress.done += 1,
                    Category::Closed => progress.closed += 1,
                }
            }
        }
    }
    AgentSchedulerTaskReleaseCatalog { releases, progress, owners: owners.into_iter().collect() }
}

fn mutate_release_directory(
    releases: &mut Vec<AgentSchedulerTaskReleaseDto>,
    request: AgentSchedulerTaskReleaseMutation,
) -> Result<(), ApiError> {
    use AgentSchedulerTaskReleaseMutation::{Archive, Create, Update};
    use task_scheduler::task_board::detail::{validate_assignee, validate_date};

    let (id, fields) = match request {
        Create { fields } => (None, fields),
        Update { id, fields } => (Some(id), fields),
        Archive { id } => {
            let release = releases
                .iter_mut()
                .find(|release| release.definition.id == id)
                .ok_or_else(|| ApiError::not_found("task release not found"))?;
            release.definition.archived = true;
            return Ok(());
        }
    };
    let name = fields.name.trim();
    if name.is_empty() {
        return Err(ApiError::bad_request("task release name must not be empty"));
    }
    let normalized = name.to_lowercase();
    if releases.iter().any(|release| {
        id.as_ref() != Some(&release.definition.id)
            && release.definition.name.to_lowercase() == normalized
    }) {
        return Err(ApiError::conflict("task release name already exists"));
    }
    let color = validate_catalog_color(fields.color, "task release")?;
    let owner = fields
        .owner
        .as_deref()
        .map(validate_assignee)
        .transpose()
        .map_err(map_bad_request)?
        .filter(|owner| !owner.is_empty())
        .map(str::to_owned);
    let start_date = validate_date(fields.start_date).map_err(map_bad_request)?;
    let release_date = validate_date(fields.release_date).map_err(map_bad_request)?;
    if matches!((&start_date, &release_date), (Some(start), Some(end)) if start > end) {
        return Err(ApiError::bad_request("task release date must be on or after its start date"));
    }

    let existing = id
        .map(|id| {
            releases
                .iter_mut()
                .find(|release| release.definition.id == id && !release.definition.archived)
                .ok_or_else(|| ApiError::not_found("task release not found"))
        })
        .transpose()?;
    let release = AgentSchedulerTaskReleaseDto {
        definition: AgentSchedulerTaskLabelDto {
            id: existing
                .as_ref()
                .map(|release| release.definition.id.clone())
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
            name: name.to_owned(),
            color,
            description: fields.description.trim().to_owned(),
            archived: false,
        },
        owner,
        status: fields.status,
        start_date,
        release_date,
    };
    if let Some(existing) = existing {
        *existing = release;
    } else {
        releases.push(release);
    }
    Ok(())
}

fn validate_catalog_color(color: String, field: &str) -> Result<String, ApiError> {
    let color = color.trim();
    if color.len() != 7
        || !color.starts_with('#')
        || !color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
    {
        return Err(ApiError::bad_request(format!("{field} color must use #RRGGBB")));
    }
    Ok(color.to_ascii_uppercase())
}

fn mutate_property_directory(
    properties: &mut Vec<AgentSchedulerTaskPropertyDto>,
    request: AgentSchedulerTaskPropertyMutation,
) -> Result<(), ApiError> {
    use AgentSchedulerTaskPropertyMutation::{Archive, Create, Update};

    match request {
        Create { name, kind, icon, description, options } => {
            let name = validate_property_name(properties, None, name)?;
            if kind.has_options() && options.is_empty() {
                return Err(ApiError::bad_request("select properties require options"));
            }
            let mut property = AgentSchedulerTaskPropertyDto {
                id: uuid::Uuid::new_v4().to_string(),
                name,
                kind,
                icon,
                description: description.trim().to_owned(),
                options: Vec::new(),
                archived: false,
            };
            add_property_options(&mut property, options)?;
            properties.push(property);
        }
        Update { id, name, icon, description, new_options, option_changes } => {
            let name =
                name.map(|name| validate_property_name(properties, Some(&id), name)).transpose()?;
            let property = properties
                .iter_mut()
                .find(|property| property.id == id)
                .ok_or_else(|| ApiError::not_found("task property not found"))?;
            if property.archived {
                return Err(ApiError::conflict("task property is archived"));
            }
            if let Some(name) = name {
                property.name = name;
            }
            if let Some(icon) = icon {
                property.icon = icon;
            }
            if let Some(description) = description {
                property.description = description.trim().to_owned();
            }
            for (id, change) in option_changes {
                let option = property
                    .options
                    .iter_mut()
                    .find(|option| option.id == id)
                    .ok_or_else(|| ApiError::not_found("task property option not found"))?;
                if option.archived && (change.name.is_some() || change.color.is_some()) {
                    return Err(ApiError::conflict("task property option is archived"));
                }
                if let Some(name) = change.name {
                    option.name = non_empty(name.trim().to_owned(), "task property option name")?;
                }
                if let Some(color) = change.color {
                    option.color = Some(validate_catalog_color(color, "task property option")?);
                }
                option.archived |= change.archive;
            }
            add_property_options(property, new_options)?;
        }
        Archive { id } => {
            let property = properties
                .iter_mut()
                .find(|property| property.id == id)
                .ok_or_else(|| ApiError::not_found("task property not found"))?;
            property.archived = true;
        }
    }
    Ok(())
}

fn validate_property_name(
    properties: &[AgentSchedulerTaskPropertyDto],
    id: Option<&str>,
    name: String,
) -> Result<String, ApiError> {
    let name = non_empty(name.trim().to_owned(), "task property name")?;
    let normalized = name.to_lowercase();
    if properties.iter().any(|property| {
        Some(property.id.as_str()) != id && property.name.to_lowercase() == normalized
    }) {
        return Err(ApiError::conflict("task property name already exists"));
    }
    Ok(name)
}

fn add_property_options(
    property: &mut AgentSchedulerTaskPropertyDto,
    new_options: Vec<vw_api_agent_scheduler::AgentSchedulerTaskPropertyOptionInput>,
) -> Result<(), ApiError> {
    use vw_api_agent_scheduler::AgentSchedulerTaskPropertyOptionInput::{Colored, Name};
    if !property.kind.has_options() && !new_options.is_empty() {
        return Err(ApiError::bad_request("only select properties accept options"));
    }
    for option in new_options {
        let (name, color) = match option {
            Name(name) => (name, None),
            Colored { name, color } => {
                (name, Some(validate_catalog_color(color, "task property option")?))
            }
        };
        property.options.push(AgentSchedulerTaskPropertyOption {
            id: uuid::Uuid::new_v4().to_string(),
            name: non_empty(name.trim().to_owned(), "task property option name")?,
            color,
            archived: false,
        });
    }
    let mut names = std::collections::HashSet::new();
    if property.options.iter().any(|option| !names.insert(option.name.to_lowercase())) {
        return Err(ApiError::bad_request("task property option names must be unique"));
    }
    Ok(())
}

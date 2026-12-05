//! 保存、项目应用、自动执行与显式步骤操作共用真实存储。
use super::*;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use task_scheduler::domain::AgentRunStatus;
use task_scheduler::runner::worktree_owner::SchedulerWorktreeOwner;
use tool_context::run_worktree::RunWorktreePort;
use vw_api_agent_scheduler::{
    AgentSchedulerCommandKindDto, AgentSchedulerCommandPayloadDto, AgentSchedulerCommandRequest,
    AgentSchedulerMoveTaskPayloadDto, AgentSchedulerSelectWorkflowRequest,
    AgentSchedulerTaskMetadataPatchDto, AgentSchedulerUpdateWorkflowHandoffRequest,
};
use vw_api_task::{
    TaskPoolWorkflowSnapshotDto, TaskPoolWorkflowStatusCategoryDto, TaskPoolWorkflowStepHandoffDto,
};
use vw_api_task_lifecycle::{TaskLifecycleWorkflowDto, TaskLifecycleWorkflowUpsertBody};
use vw_api_transport::TimestampMs;

struct StepExecutor {
    store: AgentSchedulerStore,
    started: tokio::sync::mpsc::UnboundedSender<LocalAgentExecutionRequest>,
    actions: Mutex<mpsc::Receiver<Option<bool>>>,
}
impl LocalAgentExecutor for StepExecutor {
    fn lease_workspace(&self, request: LocalAgentWorkspaceRequest) -> Result<LocalAgentWorkspace> {
        Ok(LocalAgentWorkspace {
            slot_id: None,
            branch: None,
            path: request.project_path.display().to_string(),
        })
    }
    fn execute(&self, request: LocalAgentExecutionRequest) -> Result<LocalAgentExecutionOutput> {
        self.started.send(request.clone())?;
        if let Some(return_step) =
            self.actions.lock().unwrap().recv_timeout(Duration::from_secs(10))?
        {
            owner(&self.store, &request).move_workflow_step(return_step)?;
        }
        Ok(LocalAgentExecutionOutput { raw_output: "execution result".into() })
    }
}
fn owner(
    store: &AgentSchedulerStore,
    request: &LocalAgentExecutionRequest,
) -> SchedulerWorktreeOwner {
    SchedulerWorktreeOwner {
        store: store.clone(),
        project_path: request.project_path.clone(),
        context: request.scheduler_context.clone(),
        agent_exists: |agent| Ok(agent == "main"),
        task_id: request.task_id.clone(),
        run_id: request.run_id.clone(),
        claims: Arc::new(Mutex::new(Vec::new())),
    }
}
async fn move_step(
    gateway: &StoreBackedAgentSchedulerGateway,
    context: &AgentSchedulerContext,
    key: &str,
) -> Result<()> {
    gateway
        .command(
            "project".into(),
            context.clone(),
            AgentSchedulerCommandRequest {
                task_id: "handoff".into(),
                command: AgentSchedulerCommandKindDto::Move,
                max_concurrent: None,
                reason: None,
                payload: AgentSchedulerCommandPayloadDto {
                    move_task: Some(AgentSchedulerMoveTaskPayloadDto {
                        from_status_key: None,
                        to_status_key: key.into(),
                        to_status: None,
                        order_no: Some(4),
                    }),
                    ..Default::default()
                },
            },
        )
        .await?;
    Ok(())
}
async fn finished(
    gateway: &StoreBackedAgentSchedulerGateway,
    context: &AgentSchedulerContext,
    run: &RunId,
) -> Result<()> {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if gateway
                .store
                .load_run(context, run)?
                .is_some_and(|run| run.status == AgentRunStatus::Succeeded)
            {
                return Ok::<_, anyhow::Error>(());
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await??;
    Ok(())
}
async fn started(
    receiver: &mut tokio::sync::mpsc::UnboundedReceiver<LocalAgentExecutionRequest>,
) -> Result<LocalAgentExecutionRequest> {
    Ok(tokio::time::timeout(Duration::from_secs(10), receiver.recv())
        .await?
        .expect("execution started"))
}

#[tokio::test]
async fn workflow_gateway_entry_resolves_explicit_execution_agent() -> Result<()> {
    use vw_api_agent_scheduler::TASK_BOARD_CREATE_DETAILS_METADATA_KEY;

    let directory = tempfile::tempdir()?;
    let context = owned_scheduler_context(directory.path())?;
    let store = AgentSchedulerStore::new();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let (actions, commands) = mpsc::channel();
    let mut gateway = StoreBackedAgentSchedulerGateway::with_executor(StepExecutor {
        store: store.clone(),
        started: tx,
        actions: Mutex::new(commands),
    });
    gateway.store = store;
    let workflow: TaskPoolWorkflowSnapshotDto = serde_json::from_value(json!({
        "id":"agent-selection", "label":"Agent selection", "initial_status_key":"human",
        "statuses":[{"key":"human","label":"Human","category":"unstarted"},
            {"key":"agent","label":"Agent","category":"started"}],
        "steps":[{"status_key":"human","handoff":{"kind":"keep_assignee"}},
            {"status_key":"agent","handoff":{"kind":"agent","agent_id":"worker","completion_status_key":"human"}}]
    }))?;
    gateway.store.save_task_board_workflow(&context, &workflow)?;

    let mut invalid = super::cases::create_task_request("invalid-agent");
    invalid.metadata[TASK_BOARD_CREATE_DETAILS_METADATA_KEY] = json!({
        "execution_agent": {"agent": "main", "acp_agent": "invalid"},
    });
    assert!(gateway.create_task_scoped(context.clone(), invalid).await.is_err());
    assert!(gateway.store.load_task(&context, &TaskId::new("invalid-agent")?)?.is_none());

    let mut explicit = super::cases::create_task_request("handoff");
    explicit.metadata[TASK_BOARD_CREATE_DETAILS_METADATA_KEY] = json!({
        "execution_agent": {"agent": "main"},
    });
    let created = gateway.create_task_scoped(context.clone(), explicit.clone()).await?;
    assert_eq!(created.task.status, AgentTaskStatusDto::Draft);
    move_step(&gateway, &context, "agent").await?;
    let first = started(&mut rx).await?;
    assert_eq!(first.agent.as_deref(), Some("main"));
    actions.send(None)?;
    finished(&gateway, &context, &first.run_id).await?;

    gateway.create_task_scoped(context.clone(), explicit).await?;
    move_step(&gateway, &context, "human").await?;
    move_step(&gateway, &context, "agent").await?;
    let inherited = started(&mut rx).await?;
    assert_eq!(inherited.agent.as_deref(), Some("worker"));
    actions.send(None)?;
    finished(&gateway, &context, &inherited.run_id).await?;

    let mut acp = super::cases::create_task_request("explicit-acp");
    acp.metadata = json!({"task_board.status_key": "agent"});
    acp.metadata[TASK_BOARD_CREATE_DETAILS_METADATA_KEY] = json!({
        "execution_agent": {"agent": "main", "acp_agent": "codex"},
    });
    gateway.create_task_scoped(context.clone(), acp).await?;
    let acp = started(&mut rx).await?;
    assert_eq!(acp.agent.as_deref(), Some("acp-codex"));
    assert_eq!(acp.acp_agent.as_deref(), Some("codex"));
    actions.send(None)?;
    finished(&gateway, &context, &acp.run_id).await?;
    Ok(())
}

#[tokio::test]
async fn workflow_gateway_entry_wakes_original_parent_after_batch_reparent() -> Result<()> {
    use task_scheduler::task_board::AgentTaskBoardService;
    use vw_api_agent_scheduler::{AgentSchedulerSubtaskBatchRequest, AgentSchedulerSubtaskChange, TASK_BOARD_CREATE_DETAILS_METADATA_KEY};

    let directory = tempfile::tempdir()?;
    let context = owned_scheduler_context(directory.path())?;
    let store = AgentSchedulerStore::new();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let (actions, commands) = mpsc::channel();
    let mut gateway = StoreBackedAgentSchedulerGateway::with_executor(StepExecutor {
        store: store.clone(),
        started: tx,
        actions: Mutex::new(commands),
    });
    gateway.store = store;
    let workflow: TaskPoolWorkflowSnapshotDto = serde_json::from_value(json!({
        "id":"reparent-flow", "label":"Reparent", "initial_status_key":"human",
        "statuses":[{"key":"human","label":"Human","category":"unstarted"},
            {"key":"agent","label":"Agent","category":"started"}],
        "steps":[{"status_key":"human","handoff":{"kind":"keep_assignee"}},
            {"status_key":"agent","handoff":{"kind":"agent","agent_id":"main","completion_status_key":"human"}}]
    }))?;
    gateway.store.save_task_board_workflow(&context, &workflow)?;

    for id in ["phase-parent", "other-parent"] {
        gateway.create_task_scoped(context.clone(), super::cases::create_task_request(id)).await?;
    }
    for (id, phase) in [("phase-first", 1), ("phase-next", 2)] {
        let mut request = super::cases::create_task_request(id);
        request.metadata[TASK_BOARD_CREATE_DETAILS_METADATA_KEY] = json!({
            "parent_task_id": "phase-parent", "subtask_phase": phase,
        });
        gateway.create_task_scoped(context.clone(), request).await?;
    }
    let next = TaskId::new("phase-next")?;
    AgentTaskBoardService::new(&gateway.store).move_task(&context, &next,
        AgentSchedulerMoveTaskPayloadDto {
            from_status_key: Some("human".into()), to_status_key: "agent".into(),
            to_status: None, order_no: None,
        }, None, TimestampMs(100))?.expect("queued next phase");
    let readiness = gateway.task_board_status("project".into(), context.clone()).await?;
    let blocked = readiness.tasks.iter().find(|task| task.task_id.as_ref() == next.as_str()).unwrap();
    assert!(matches!(blocked.read_model.dispatch_blocker.as_ref(),
        Some(vw_api_agent_scheduler::AgentSchedulerDispatchBlockerDto::SubtaskPhase { phase: 1, .. })));

    let updated = gateway.change_subtasks(context.clone(), "phase-parent".into(), AgentSchedulerSubtaskBatchRequest {
        task_ids: vec!["phase-first".into()],
        change: AgentSchedulerSubtaskChange::Parent { parent_task_id: Some("other-parent".into()) },
    }).await?;
    assert_eq!(updated.updated, ["phase-first"]);
    let launched = started(&mut rx).await?;
    assert_eq!(launched.task_id, next);
    actions.send(None)?;
    finished(&gateway, &context, &launched.run_id).await?;
    Ok(())
}

#[tokio::test]
async fn project_handoff_edit_persists_one_step_and_rejects_stale_snapshot() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let context = owned_scheduler_context(directory.path())?;
    let store = AgentSchedulerStore::new();
    let (started, _) = tokio::sync::mpsc::unbounded_channel();
    let (_, actions) = mpsc::channel();
    let mut gateway = StoreBackedAgentSchedulerGateway::with_executor(StepExecutor {
        store: store.clone(),
        started,
        actions: Mutex::new(actions),
    });
    gateway.store = store;

    let default = task_scheduler::lifecycle_bridge::builtin_task_workflow_snapshot();
    let request = AgentSchedulerUpdateWorkflowHandoffRequest {
        status_key: "running".into(),
        handoff: TaskPoolWorkflowStepHandoffDto::Member {
            member_id: context.scope().project_scope().user_id().as_ref().to_owned(),
        },
        expected_workflow: None,
    };
    let saved = gateway.update_task_board_workflow_handoff(
        "project".into(), context.clone(), request.clone(),
    ).await?.workflow.unwrap();
    let mut expected = default.clone();
    expected.steps.iter_mut().find(|step| step.status_key == "running").unwrap().handoff =
        request.handoff.clone();
    assert_eq!(saved, expected);

    let stale = AgentSchedulerUpdateWorkflowHandoffRequest {
        handoff: TaskPoolWorkflowStepHandoffDto::KeepAssignee,
        ..request
    };
    assert!(gateway.update_task_board_workflow_handoff(
        "project".into(), context.clone(), stale,
    ).await.is_err());
    assert_eq!(gateway.store.load_task_board_workflow(&context)?, Some(expected));

    let preset = task_lifecycle::store::workflow_by_id(
        agent_database::GlobalDatabase::new(gateway.store.database_path())?,
        context.scope().project_scope().tenant_scope().clone(),
        default.id.clone(),
    ).await?;
    assert_eq!(TaskPoolWorkflowSnapshotDto::from(preset), default);
    Ok(())
}

#[tokio::test]
async fn workflow_handoff_saved_workflow_runs_returns_reenters_and_completes() -> Result<()> {
    for terminal_category in ["done", "closed"] {
        let directory = tempfile::tempdir()?;
        let context = owned_scheduler_context(directory.path())?;
        let store = AgentSchedulerStore::new();
        let database = agent_database::GlobalDatabase::new(store.database_path())?;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let (actions, commands) = mpsc::channel();
        let mut gateway = StoreBackedAgentSchedulerGateway::with_executor(StepExecutor {
            store: store.clone(),
            started: tx,
            actions: Mutex::new(commands),
        });
        gateway.store = store;
        let tenant = context.scope().project_scope().tenant_scope().clone();
        let login_user = context.scope().project_scope().user_id().as_ref();
        let workflow: TaskLifecycleWorkflowDto = serde_json::from_value(json!({
            "id":format!("handoff-flow-{}", uuid::Uuid::new_v4()), "label":"Handoff", "initial_status_key":"human", "built_in":false,
            "statuses":[{"key":"human","label":"Human","category":"unstarted"},
                {"key":"agent","label":"Agent","category":"started"},
                {"key":"done","label":"Done","category":terminal_category}],
            "steps":[{"status_key":"human","handoff":{"kind":"member","member_id":login_user}},
                {"status_key":"agent","handoff":{"kind":"agent","agent_id":"main","instructions":"Inspect evidence", "return_status_key":"human", "completion_status_key":"done"}},
                {"status_key":"done","handoff":{"kind":"keep_assignee"}}]
        }))?;
        let saved = task_lifecycle::store::create_workflow(
            database,
            tenant,
            TaskLifecycleWorkflowUpsertBody { workflow },
        )
        .await?;
        let selected = gateway
            .select_task_board_workflow(
                "project".into(),
                context.clone(),
                AgentSchedulerSelectWorkflowRequest {
                    workflow_id: saved.id.clone(),
                    expected_workflow: None,
                },
            )
            .await?
            .workflow
            .unwrap();
        assert_eq!(selected, TaskPoolWorkflowSnapshotDto::from(saved));
        let created = gateway
            .create_task_scoped(context.clone(), super::cases::create_task_request("handoff"))
            .await?;
        assert_eq!(created.task.status, AgentTaskStatusDto::Draft);
        assert_eq!(created.task.metadata["assignee"], login_user);

        move_step(&gateway, &context, "agent").await?;
        let first = started(&mut rx).await?;
        assert_eq!(first.agent.as_deref(), Some("main"));
        assert!(first.prompt.contains("Inspect evidence"));
        // Sorting/repeated moves must not create another entry or consume ownership.
        move_step(&gateway, &context, "agent").await?;
        let before = gateway.store.load_task(&context, &first.task_id)?.unwrap();
        assert_eq!(before.metadata["task_board.entry_revision"], 2);
        actions.send(None)?;
        finished(&gateway, &context, &first.run_id).await?;
        let snapshot = gateway.task_board_status("project".into(), context.clone()).await?;
        assert_eq!(snapshot.tasks[0].status_key, "agent");
        assert_eq!(snapshot.tasks[0].status, Some(AgentTaskStatusDto::Completed));
        assert_eq!(
            snapshot.tasks[0].read_model.status_category,
            Some(TaskPoolWorkflowStatusCategoryDto::Started)
        );
        assert!(owner(&gateway.store, &first).move_workflow_step(false).is_err());

        move_step(&gateway, &context, "human").await?;
        move_step(&gateway, &context, "agent").await?;
        let second = started(&mut rx).await?;
        assert_ne!(first.run_id, second.run_id);
        actions.send(Some(true))?;
        finished(&gateway, &context, &second.run_id).await?;
        let returned = gateway.task_board_status("project".into(), context.clone()).await?;
        assert_eq!(returned.tasks[0].status_key, "human");
        assert_eq!(returned.tasks[0].read_model.assignee.as_deref(), Some(login_user));
        assert_eq!(returned.tasks[0].status, Some(AgentTaskStatusDto::Draft));

        move_step(&gateway, &context, "agent").await?;
        let third = started(&mut rx).await?;
        assert!(owner(&gateway.store, &second).move_workflow_step(false).is_err());
        actions.send(Some(false))?;
        finished(&gateway, &context, &third.run_id).await?;
        let completed = gateway.task_board_status("project".into(), context.clone()).await?;
        assert_eq!(completed.tasks[0].status_key, "done");
        assert_eq!(
            completed.tasks[0].read_model.status_category,
            Some(if terminal_category == "done" {
                TaskPoolWorkflowStatusCategoryDto::Done
            } else {
                TaskPoolWorkflowStatusCategoryDto::Closed
            })
        );
        assert_eq!(
            completed.tasks[0].status,
            Some(if terminal_category == "done" {
                AgentTaskStatusDto::Completed
            } else {
                AgentTaskStatusDto::Cancelled
            })
        );
        assert!(rx.try_recv().is_err());

        let mut request = super::cases::create_task_request("terminal-at-creation");
        request.metadata = json!({ "task_board.status_key": "done" });
        let created = gateway.create_task_scoped(context.clone(), request).await?;
        assert_eq!(created.task.metadata["task_board.status_key"], "done");

        move_step(&gateway, &context, "human").await?;
        let snapshot = gateway.task_board_status("project".into(), context.clone()).await?;
        assert!(snapshot.tasks.iter().any(|task| {
            task.task_id.as_ref() == "terminal-at-creation" && task.status_key == "done"
        }));
        assert!(snapshot.tasks.iter().any(|task| {
            task.task_id.as_ref() == "handoff" && task.status_key == "human"
        }));
    }
    Ok(())
}

#[tokio::test]
async fn workflow_handoff_manual_takeover_rejects_old_run_and_isolates_scopes() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let context = owned_scheduler_context(directory.path())?;
    let store = AgentSchedulerStore::new();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let (actions, commands) = mpsc::channel();
    let mut gateway = StoreBackedAgentSchedulerGateway::with_executor(StepExecutor {
        store: store.clone(),
        started: tx,
        actions: Mutex::new(commands),
    });
    gateway.store = store;
    let workflow: TaskPoolWorkflowSnapshotDto = serde_json::from_value(json!({
        "id":"takeover", "label":"Takeover", "initial_status_key":"human",
        "statuses":[{"key":"human","label":"Human","category":"unstarted"}, {"key":"agent","label":"Agent","category":"started"}],
        "steps":[{"status_key":"human","handoff":{"kind":"member","member_id":context.scope().project_scope().user_id().as_ref()}},
            {"status_key":"agent","handoff":{"kind":"agent","agent_id":"main","completion_status_key":"human"}}]
    }))?;
    gateway.store.save_task_board_workflow(&context, &workflow)?;
    gateway
        .create_task_scoped(context.clone(), super::cases::create_task_request("handoff"))
        .await?;
    move_step(&gateway, &context, "agent").await?;
    let running = started(&mut rx).await?;
    move_step(&gateway, &context, "human").await?;
    assert!(owner(&gateway.store, &running).move_workflow_step(false).is_err());
    actions.send(None)?;
    finished(&gateway, &context, &running.run_id).await?;
    let snapshot = gateway.task_board_status("project".into(), context.clone()).await?;
    assert_eq!(snapshot.tasks[0].status_key, "human");
    assert_eq!(snapshot.tasks[0].status, Some(AgentTaskStatusDto::Draft));
    for scope in [
        ProjectScope::new(
            context.scope().project_scope().tenant_scope().clone(),
            "another-project".into(),
        )?,
        ProjectScope::new(
            TenantScope::new("other-platform", "other-company")?,
            context.scope().project_scope().project_id().clone(),
        )?,
    ] {
        let other = AgentSchedulerContext::new(
            vw_api_agent_scheduler::AgentSchedulerScope::new(scope),
            directory.path(),
        )?;
        assert!(gateway.store.load_task(&other, &running.task_id)?.is_none());
        assert!(gateway.store.load_run(&other, &running.run_id)?.is_none());
        assert!(gateway.store.load_task_board_workflow(&other)?.is_none());
        assert!(move_step(&gateway, &other, "human").await.is_err());
    }
    // Generic metadata edits cannot remove the fence or execution routing.
    for key in ["task_board.active_run_id", "agent", "assignee"] {
        assert!(
            task_scheduler::task_board::AgentTaskBoardService::new(&gateway.store)
                .update_metadata(
                    &context,
                    &running.task_id,
                    AgentSchedulerTaskMetadataPatchDto {
                        metadata_remove_keys: vec![key.into()],
                        ..Default::default()
                    },
                    None,
                    TimestampMs(200),
                )
                .is_err()
        );
    }
    Ok(())
}

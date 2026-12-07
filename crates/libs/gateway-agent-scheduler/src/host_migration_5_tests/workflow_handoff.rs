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
    AgentSchedulerTaskMetadataPatchDto, AgentSchedulerTaskMetadataUpdateRequest,
    AgentSchedulerUpdateWorkflowHandoffRequest,
};
use vw_api_task::{
    TaskPoolWorkflowSnapshotDto, TaskPoolWorkflowStatusCategoryDto, TaskPoolWorkflowStepHandoffDto,
};
use vw_api_task_lifecycle::{TaskLifecycleWorkflowDto, TaskLifecycleWorkflowUpsertBody};
use vw_api_transport::TimestampMs;

enum StepAction {
    Finish,
    Complete,
    Return,
    Fail,
}

struct StepExecutor {
    store: AgentSchedulerStore,
    started: tokio::sync::mpsc::UnboundedSender<LocalAgentExecutionRequest>,
    actions: Mutex<mpsc::Receiver<StepAction>>,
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
        match self.actions.lock().unwrap().recv_timeout(Duration::from_secs(10))? {
            StepAction::Finish => {}
            StepAction::Complete => {
                owner(&self.store, &request).move_workflow_step(false)?;
            }
            StepAction::Return => {
                owner(&self.store, &request).move_workflow_step(true)?;
            }
            StepAction::Fail => anyhow::bail!("test executor failed"),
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
        agent_exists: |_, agent| Ok(matches!(agent, "main" | "worker" | "agent-a")),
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
async fn task_board_handoff_e2e_task_board_execution_ownership_keeps_snapshot_until_reentry() -> Result<()> {
    use task_scheduler::task_board::{WORKFLOW_STEP_EXECUTION_KEY, workflow_step_execution};
    use vw_api_agent_scheduler::{AgentSchedulerBulkCommandRequest, AgentSchedulerCopyTaskRequest, TASK_BOARD_CREATE_DETAILS_METADATA_KEY, TASK_REPLY_PROFILE_PREFIX};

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
    let mut workflow: TaskPoolWorkflowSnapshotDto = serde_json::from_value(json!({
        "id":"agent-selection", "label":"Agent selection", "initial_status_key":"human",
        "statuses":[{"key":"human","label":"Human","category":"unstarted"},
            {"key":"agent","label":"Agent","category":"started"}],
        "steps":[{"status_key":"human","handoff":{"kind":"keep_assignee"}},
            {"status_key":"agent","handoff":{"kind":"agent","agent_id":"retired-agent","instructions":"Run the task",
                "completion_status_key":"human","execution":{"model":"conn/v1","reasoning_effort":"high"}}}]
    }))?;
    gateway.store.save_task_board_workflow(&context, &workflow)?;
    let mut request = super::cases::create_task_request("handoff");
    request.metadata[TASK_BOARD_CREATE_DETAILS_METADATA_KEY] = json!({
        "execution_agent": {"agent": "main", "acp_agent": "codex"},
    });
    let created = gateway.create_task_scoped(context.clone(), request.clone()).await?;
    assert_eq!(created.task.status, AgentTaskStatusDto::Draft);
    assert!(move_step(&gateway, &context, "agent").await.is_err());

    let first_handoff: TaskPoolWorkflowStepHandoffDto = serde_json::from_value(json!({
        "kind":"agent","agent_id":"worker","instructions":"Run the task",
        "completion_status_key":"human","execution":{"model":"conn/v1","reasoning_effort":"high"}
    }))?;
    workflow = gateway.update_task_board_workflow_handoff(
        "project".into(), context.clone(), AgentSchedulerUpdateWorkflowHandoffRequest {
            status_key: "agent".into(),
            expected_workflow: Some(workflow.clone()),
            handoff: first_handoff.clone(),
        },
    ).await?.workflow.unwrap();

    move_step(&gateway, &context, "agent").await?;
    let first = started(&mut rx).await?;
    assert_eq!(first.agent.as_deref(), Some("worker"));
    assert!(first.acp_agent.is_none());
    assert_eq!(first.model.as_deref(), Some("conn/v1"));
    assert_eq!(serde_json::to_value(first.reasoning_effort)?, "high");
    assert!(first.prompt.contains("Run the task"));
    let before = gateway.store.load_task(&context, &first.task_id)?.unwrap();
    let entry = workflow_step_execution(&before)?.unwrap();
    assert_eq!(entry.entry_revision, 2);
    assert_eq!(entry.handoff, first_handoff);
    let replay = gateway.create_task_scoped(context.clone(), request).await?;
    assert!(replay.task.metadata.get(WORKFLOW_STEP_EXECUTION_KEY).is_none());
    assert!(replay.task.metadata.get("agent").is_none());

    let copied = gateway.copy_task(
        context.clone(),
        "handoff".into(),
        AgentSchedulerCopyTaskRequest { request_id: uuid::Uuid::new_v4().to_string() },
    ).await?;
    let copied = gateway.store.load_task(&context, &TaskId::new(copied.task_id)?)?.unwrap();
    assert!(workflow_step_execution(&copied)?.is_none());
    assert!(copied.metadata.get("agent").is_none());

    for patch in [
        json!({"model":"conn/override"}),
        json!({"agent":"main"}),
        json!({"acp_agent":"codex"}),
        json!({"reasoning_effort":"low"}),
        json!({"metadata_merge":{"model":"conn/override"}}),
        json!({"metadata_remove_keys":["reasoning_effort"]}),
        json!({"metadata_merge":{(WORKFLOW_STEP_EXECUTION_KEY): {}}}),
        json!({"metadata_remove_keys":[WORKFLOW_STEP_EXECUTION_KEY]}),
    ] {
        let patch: AgentSchedulerTaskMetadataPatchDto = serde_json::from_value(patch)?;
        assert!(gateway.update_task_metadata(
            "project".into(), context.clone(), "handoff".into(),
            AgentSchedulerTaskMetadataUpdateRequest { patch: patch.clone(), reason: None },
        ).await.is_err());
        let command = AgentSchedulerCommandRequest {
            task_id: "handoff".into(),
            command: AgentSchedulerCommandKindDto::UpdateMetadata,
            max_concurrent: None,
            reason: None,
            payload: AgentSchedulerCommandPayloadDto { metadata_update: Some(patch), ..Default::default() },
        };
        let bulk = gateway.bulk_command("project".into(), context.clone(), AgentSchedulerBulkCommandRequest {
            commands: vec![command], stop_on_error: false,
        }).await?;
        assert_eq!((bulk.accepted, bulk.rejected), (0, 1));
    }
    let unchanged = gateway.store.load_task(&context, &first.task_id)?.unwrap();
    assert_eq!(workflow_step_execution(&unchanged)?, Some(entry));

    actions.send(StepAction::Fail)?;
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if gateway.store.load_task(&context, &first.task_id)?.unwrap().status == AgentTaskStatus::Failed {
                return Ok::<_, anyhow::Error>(());
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await??;
    let replacement = serde_json::from_value(json!({
        "kind":"agent","agent_id":"agent-a","instructions":"Check the result",
        "completion_status_key":"human","execution":{"model":"conn/v2","tool_ids":[]}
    }))?;
    gateway.update_task_board_workflow_handoff(
        "project".into(), context.clone(), AgentSchedulerUpdateWorkflowHandoffRequest {
            status_key: "agent".into(),
            expected_workflow: Some(workflow),
            handoff: replacement,
        },
    ).await?;

    gateway.command("project".into(), context.clone(), AgentSchedulerCommandRequest {
        task_id: "handoff".into(),
        command: AgentSchedulerCommandKindDto::Retry,
        max_concurrent: None,
        reason: None,
        payload: Default::default(),
    }).await?;
    let retried = started(&mut rx).await?;
    assert_eq!(retried.agent.as_deref(), Some("worker"));
    assert!(retried.prompt.contains("Run the task"));
    actions.send(StepAction::Complete)?;
    finished(&gateway, &context, &retried.run_id).await?;
    let next_step = gateway.store.load_task(&context, &first.task_id)?.unwrap();
    assert!(workflow_step_execution(&next_step)?.is_none());
    assert!(next_step.metadata.get("agent").is_none());
    let detail = gateway.task_detail(context.clone(), "handoff".into()).await?;
    assert_eq!(detail.reply_agent, Some(format!("{TASK_REPLY_PROFILE_PREFIX}worker")));

    move_step(&gateway, &context, "agent").await?;
    let later = started(&mut rx).await?;
    assert_eq!(later.agent.as_deref(), Some("agent-a"));
    assert_eq!(later.model.as_deref(), Some("conn/v2"));
    assert!(later.prompt.contains("Check the result"));
    let newer = gateway.store.load_task(&context, &first.task_id)?.unwrap();
    assert_eq!(newer.metadata[WORKFLOW_STEP_EXECUTION_KEY]["handoff"]["execution"]["model"], "conn/v2");
    let stale = gateway.store.transition_task_status_with_metadata(
        &context, &first.task_id, AgentTaskStatus::Running, before.metadata, TimestampMs(500),
    ).unwrap_err();
    assert!(stale.to_string().contains("workflow step changed"));
    actions.send(StepAction::Finish)?;
    finished(&gateway, &context, &later.run_id).await?;
    Ok(())
}

#[tokio::test]
async fn workflow_gateway_entry_wakes_original_parent_after_batch_reparent() -> Result<()> {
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
            {"status_key":"agent","handoff":{"kind":"agent","agent_id":"main","instructions":"Run the task","completion_status_key":"human"}}]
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
    let moved = gateway.change_subtasks(context.clone(), "phase-parent".into(), AgentSchedulerSubtaskBatchRequest {
        task_ids: vec![next.as_str().into()],
        change: AgentSchedulerSubtaskChange::Status { status_key: "agent".into() },
    }).await?;
    assert_eq!(moved.updated, ["phase-next"]);
    assert!(moved.failed.is_empty());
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
    assert_eq!(launched.agent.as_deref(), Some("main"));
    actions.send(StepAction::Finish)?;
    finished(&gateway, &context, &launched.run_id).await?;
    Ok(())
}

#[tokio::test]
async fn workflow_phased_subtasks_end_to_end() -> Result<()> {
    use vw_api_agent_scheduler::{
        AgentSchedulerDispatchBlockerDto, AgentSchedulerReplaceTaskGraphRequest,
        AgentSchedulerSubtaskBatchRequest, AgentSchedulerSubtaskChange,
        AgentSchedulerTaskBoardStatusResponse, AgentSchedulerTaskBoardTaskDto,
        AgentSchedulerTaskGraphEdgeDto, AgentSchedulerTaskGraphReadinessDto,
        TASK_BOARD_CREATE_DETAILS_METADATA_KEY,
    };

    const PARENT: &str = "phase-parent";
    const OTHER_PARENT: &str = "other-parent";
    const FIRST: &str = "phase-first";
    const PEER: &str = "phase-peer";
    const MIDDLE: &str = "phase-middle";
    const LATER: &str = "phase-later";
    const INDEPENDENT: &str = "independent";

    fn entry<'a>(
        snapshot: &'a AgentSchedulerTaskBoardStatusResponse,
        id: &str,
    ) -> &'a AgentSchedulerTaskBoardTaskDto {
        snapshot
            .tasks
            .iter()
            .find(|task| task.task_id.as_ref() == id)
            .expect("task in project board")
    }

    let directory = tempfile::tempdir()?;
    let context = owned_scheduler_context(directory.path())?;
    let scope = context.scope().project_scope();
    let project_id = scope.project_id().as_ref();
    let user = scope.user_id().as_ref();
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
        "id": "phased-handoff", "label": "Phased handoff", "initial_status_key": "human",
        "statuses": [
            {"key": "human", "label": "Human", "category": "unstarted"},
            {"key": "build", "label": "Build", "category": "started"},
            {"key": "review", "label": "Review", "category": "started"},
            {"key": "done", "label": "Done", "category": "done"}
        ],
        "steps": [
            {"status_key": "human", "handoff": {"kind": "member", "member_id": user}},
            {"status_key": "build", "handoff": {"kind": "agent", "agent_id": "worker", "instructions": "Build the task", "completion_status_key": "review", "return_status_key": "human"}},
            {"status_key": "review", "handoff": {"kind": "agent", "agent_id": "agent-a", "instructions": "Review the task", "completion_status_key": "done", "return_status_key": "human"}},
            {"status_key": "done", "handoff": {"kind": "keep_assignee"}}
        ]
    }))?;
    gateway.store.save_task_board_workflow(&context, &workflow)?;

    let snapshot = || gateway.task_board_status(project_id.to_string(), context.clone());
    let move_children = |ids: &[&str], step: &str| {
        gateway.change_subtasks(
            context.clone(),
            PARENT.into(),
            AgentSchedulerSubtaskBatchRequest {
                task_ids: ids.iter().map(|id| (*id).into()).collect(),
                change: AgentSchedulerSubtaskChange::Status { status_key: step.into() },
            },
        )
    };
    for id in [PARENT, OTHER_PARENT] {
        gateway.create_task_scoped(context.clone(), super::cases::create_task_request(id)).await?;
    }
    let mut first_request = super::cases::create_task_request(FIRST);
    first_request.metadata = json!({ "task_board.status_key": "build" });
    first_request.metadata[TASK_BOARD_CREATE_DETAILS_METADATA_KEY] = json!({
        "parent_task_id": PARENT, "subtask_phase": 1, "execution_agent": {"agent": "main"}
    });
    gateway.create_task_scoped(context.clone(), first_request.clone()).await?;
    let first = started(&mut rx).await?;
    assert_eq!(first.task_id.as_str(), FIRST);
    assert_eq!(first.agent.as_deref(), Some("worker"));
    assert!(first.prompt.contains("Build the task"));
    assert!(!first.prompt.contains("Review the task"));
    for (id, parent, phase, status) in [
        (PEER, PARENT, 1, "build"),
        (MIDDLE, PARENT, 2, "build"),
        (LATER, PARENT, 3, "human"),
        (INDEPENDENT, OTHER_PARENT, 3, "build"),
    ] {
        let mut request = super::cases::create_task_request(id);
        request.metadata = json!({ "task_board.status_key": status });
        request.metadata[TASK_BOARD_CREATE_DETAILS_METADATA_KEY] = json!({
            "parent_task_id": parent, "subtask_phase": phase
        });
        gateway.create_task_scoped(context.clone(), request).await?;
    }

    let edge = AgentSchedulerTaskGraphEdgeDto {
        predecessor_task_id: FIRST.into(),
        successor_task_id: LATER.into(),
    };
    gateway
        .replace_task_graph(
            project_id.to_string(),
            context.clone(),
            AgentSchedulerReplaceTaskGraphRequest { edges: vec![edge.clone()] },
        )
        .await?;
    assert_eq!(move_children(&[LATER], "build").await?.updated, [LATER]);
    let graph = gateway.task_graph(project_id.to_string(), context.clone()).await?;
    assert_eq!(graph.edges, [edge]);
    let waiting = graph.tasks.iter().find(|task| task.task_id == LATER).unwrap();
    assert_eq!(waiting.readiness, AgentSchedulerTaskGraphReadinessDto::WaitingDependencies);
    assert_eq!(waiting.waiting_task_ids, [FIRST]);
    let blocked = snapshot().await?;
    assert_eq!(entry(&blocked, FIRST).status, Some(AgentTaskStatusDto::Running));
    // 第一条运行仍持有项目目录的独占锁。同阶段和另一父任务均可通过阶段门禁。
    for id in [PEER, INDEPENDENT] {
        let ready = entry(&blocked, id);
        assert_eq!(ready.status, Some(AgentTaskStatusDto::Queued));
        assert!(ready.read_model.dispatch_blocker.is_none());
    }
    let later = entry(&blocked, LATER);
    assert_eq!(later.read_model.subtask_phase, Some(3));
    assert_eq!(later.read_model.parent_task_id.as_deref(), Some(PARENT));
    assert_eq!(
        later.read_model.dispatch_blocker,
        Some(AgentSchedulerDispatchBlockerDto::SubtaskPhase {
            phase: 1,
            task_ids: vec![FIRST.into(), PEER.into()],
        })
    );
    assert!(later.run_id.is_none());
    assert_eq!(entry(&blocked, MIDDLE).read_model.subtask_phase, Some(2));
    assert_eq!(entry(&blocked, MIDDLE).read_model.dispatch_blocker, later.read_model.dispatch_blocker);
    assert!(entry(&blocked, MIDDLE).run_id.is_none());

    first_request.metadata["task_board.status_key"] = json!("done");
    first_request.metadata[TASK_BOARD_CREATE_DETAILS_METADATA_KEY]["execution_agent"] =
        json!({"agent": "retired-agent"});
    let replay = gateway.create_task_scoped(context.clone(), first_request).await?;
    assert_eq!(replay.task.metadata["task_board.status_key"], "build");
    assert_eq!(move_children(&[FIRST], "build").await?.updated, [FIRST]);
    assert_eq!(entry(&snapshot().await?, FIRST).run_id.as_deref(), Some(first.run_id.as_str()));

    let other_directory = tempfile::tempdir()?;
    let other_context = owned_scheduler_context(other_directory.path())?;
    let mut local_request = super::cases::create_task_request("other-scope-task");
    local_request.metadata = json!({ "task_board.status_key": "pool" });
    gateway.create_task_scoped(other_context.clone(), local_request).await?;
    gateway.task_detail(other_context.clone(), "other-scope-task".into()).await?;
    assert!(gateway.task_detail(other_context.clone(), FIRST.into()).await.is_err());
    let mut cross_project_child = super::cases::create_task_request("cross-project-child");
    cross_project_child.metadata[TASK_BOARD_CREATE_DETAILS_METADATA_KEY] =
        json!({"parent_task_id": PARENT, "subtask_phase": 1});
    assert!(gateway.create_task_scoped(other_context, cross_project_child).await.is_err());

    actions.send(StepAction::Finish)?;
    finished(&gateway, &context, &first.run_id).await?;
    let mut subsequent = std::collections::BTreeSet::new();
    for _ in 0..2 {
        let run = started(&mut rx).await?;
        assert_eq!(run.agent.as_deref(), Some("worker"));
        assert!(subsequent.insert(run.task_id.as_str().to_owned()));
        assert_eq!(entry(&snapshot().await?, FIRST).status_key, "build");
        actions.send(StepAction::Finish)?;
        finished(&gateway, &context, &run.run_id).await?;
    }
    assert_eq!(subsequent.into_iter().collect::<Vec<_>>(), [INDEPENDENT, PEER]);
    let completed = snapshot().await?;
    for id in [FIRST, PEER] {
        let task = entry(&completed, id);
        assert_eq!(task.status, Some(AgentTaskStatusDto::Completed));
        assert_eq!(task.status_key, "build");
        assert_eq!(
            task.read_model.status_category,
            Some(TaskPoolWorkflowStatusCategoryDto::Started)
        );
    }
    assert_eq!(
        entry(&completed, LATER).read_model.dispatch_blocker,
        later.read_model.dispatch_blocker
    );
    assert!(entry(&completed, LATER).run_id.is_none());

    assert_eq!(move_children(&[FIRST], "review").await?.updated, [FIRST]);
    let review = started(&mut rx).await?;
    assert_eq!(review.task_id.as_str(), FIRST);
    assert_eq!(review.agent.as_deref(), Some("agent-a"));
    assert!(review.prompt.contains("Review the task"));
    assert!(!review.prompt.contains("Build the task"));
    assert!(review.prompt.contains(r#"{"action":"return"}"#));
    assert_ne!(review.run_id, first.run_id);
    assert!(owner(&gateway.store, &first).move_workflow_step(false).is_err());
    actions.send(StepAction::Return)?;
    finished(&gateway, &context, &review.run_id).await?;
    let returned = snapshot().await?;
    assert_eq!(entry(&returned, FIRST).status_key, "human");
    assert_eq!(entry(&returned, FIRST).read_model.assignee.as_deref(), Some(user));
    assert!(entry(&returned, LATER).run_id.is_none());

    assert_eq!(move_children(&[FIRST], "review").await?.updated, [FIRST]);
    let reentered = started(&mut rx).await?;
    assert_eq!(reentered.task_id.as_str(), FIRST);
    assert_eq!(reentered.agent.as_deref(), Some("agent-a"));
    assert_ne!(reentered.run_id, review.run_id);
    actions.send(StepAction::Complete)?;
    finished(&gateway, &context, &reentered.run_id).await?;
    let terminal = snapshot().await?;
    assert_eq!(entry(&terminal, FIRST).status_key, "done");
    assert_eq!(
        entry(&terminal, LATER).read_model.dispatch_blocker,
        Some(AgentSchedulerDispatchBlockerDto::SubtaskPhase {
            phase: 1,
            task_ids: vec![PEER.into()],
        })
    );

    let batch = move_children(&[FIRST, PEER], "done").await?;
    assert_eq!(batch.updated, [FIRST, PEER]);
    assert!(batch.failed.is_empty());

    let middle = started(&mut rx).await?;
    assert_eq!(middle.task_id.as_str(), MIDDLE);
    assert_eq!(middle.agent.as_deref(), Some("worker"));
    assert!(middle.prompt.contains("Build the task"));
    assert!(middle.prompt.contains(r#"{"action":"complete"}"#));
    let phase_two_blocker = Some(AgentSchedulerDispatchBlockerDto::SubtaskPhase {
        phase: 2,
        task_ids: vec![MIDDLE.into()],
    });
    assert_eq!(entry(&snapshot().await?, LATER).read_model.dispatch_blocker, phase_two_blocker);

    actions.send(StepAction::Fail)?;
    let failed = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let board = snapshot().await?;
            if entry(&board, MIDDLE).status == Some(AgentTaskStatusDto::Failed) {
                return Ok::<_, anyhow::Error>(board);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await??;
    assert_eq!(entry(&failed, MIDDLE).status_key, "build");
    assert_eq!(entry(&failed, LATER).read_model.dispatch_blocker, phase_two_blocker);
    assert!(entry(&failed, LATER).run_id.is_none());

    gateway.command(
        project_id.to_string(),
        context.clone(),
        AgentSchedulerCommandRequest {
            task_id: MIDDLE.into(),
            command: AgentSchedulerCommandKindDto::Retry,
            max_concurrent: None,
            reason: None,
            payload: Default::default(),
        },
    ).await?;
    let retry = started(&mut rx).await?;
    assert_eq!(retry.task_id.as_str(), MIDDLE);
    assert_ne!(retry.run_id, middle.run_id);
    assert!(retry.prompt.contains("Build the task"));
    actions.send(StepAction::Complete)?;
    finished(&gateway, &context, &retry.run_id).await?;

    let middle_review = started(&mut rx).await?;
    assert_eq!(middle_review.task_id.as_str(), MIDDLE);
    assert_eq!(middle_review.agent.as_deref(), Some("agent-a"));
    assert!(middle_review.prompt.contains("Review the task"));
    assert!(!middle_review.prompt.contains("Build the task"));
    assert_eq!(entry(&snapshot().await?, LATER).read_model.dispatch_blocker, phase_two_blocker);
    actions.send(StepAction::Complete)?;
    finished(&gateway, &context, &middle_review.run_id).await?;

    let launched = started(&mut rx).await?;
    assert_eq!(launched.task_id.as_str(), LATER);
    assert_eq!(launched.agent.as_deref(), Some("worker"));
    assert_eq!(entry(&snapshot().await?, MIDDLE).status_key, "done");
    actions.send(StepAction::Finish)?;
    finished(&gateway, &context, &launched.run_id).await?;

    assert_eq!(move_children(&[LATER], "build").await?.updated, [LATER]);
    let final_board = snapshot().await?;
    let later = entry(&final_board, LATER);
    assert_eq!(later.run_id.as_deref(), Some(launched.run_id.as_str()));
    assert_eq!(later.status, Some(AgentTaskStatusDto::Completed));
    assert!(later.read_model.dispatch_blocker.is_none());
    let events = gateway
        .task_board_events(
            project_id.to_string(),
            context.clone(),
            AgentSchedulerProjectEventsQuery { after_cursor: None, limit: None },
        )
        .await?;
    let phase_three_starts: Vec<_> = events
        .events
        .iter()
        .filter(|event| {
            event.task_id.as_ref() == LATER && event.kind == AgentEventKindDto::RunStarted
        })
        .map(|event| event.run_id.as_deref())
        .collect();
    assert_eq!(phase_three_starts, [Some(launched.run_id.as_str())]);
    assert!(rx.try_recv().is_err());
    Ok(())
}

#[tokio::test]
async fn task_board_handoff_e2e_project_handoff_edit_persists_one_step_and_rejects_stale_snapshot()
-> Result<()> {
    use axum::{
        Extension, Router,
        body::Body,
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;
    use vw_api_agent_scheduler::AgentSchedulerTaskBoardWorkflowResponse;

    let directory = tempfile::tempdir()?;
    let project_id = crate::routes_tests::scheduler_project_id(directory.path());
    let tenant = agent_project::default_tenant_scope();
    let context = crate::resolve_project_context(tenant.clone(), &project_id).await?;
    let store = AgentSchedulerStore::new();
    let (started, _) = tokio::sync::mpsc::unbounded_channel();
    let (_, actions) = mpsc::channel();
    let mut gateway = StoreBackedAgentSchedulerGateway::with_executor(StepExecutor {
        store: store.clone(),
        started,
        actions: Mutex::new(actions),
    });
    gateway.store = store;
    let gateway = Arc::new(gateway);
    let router: Router = crate::router_with_gateway(gateway.clone()).layer(Extension(tenant));
    let uri = format!("/agent-scheduler/projects/{project_id}/workflow");
    let patch = |request: &AgentSchedulerUpdateWorkflowHandoffRequest| {
        router.clone().oneshot(
            Request::patch(&uri)
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(request).unwrap()))
                .unwrap(),
        )
    };

    let default = task_scheduler::lifecycle_bridge::builtin_task_workflow_snapshot();
    let contract: serde_json::Value = serde_json::from_str(include_str!(
        "../../../api-agent-scheduler/tests/fixtures/task_board_handoff.json"
    ))?;
    let request = AgentSchedulerUpdateWorkflowHandoffRequest {
        status_key: "running".into(),
        handoff: serde_json::from_value(contract["handoff"].clone())?,
        expected_workflow: None,
    };
    let response = patch(&request).await?;
    assert_eq!(response.status(), StatusCode::OK);
    let saved: AgentSchedulerTaskBoardWorkflowResponse =
        serde_json::from_slice(&axum::body::to_bytes(response.into_body(), 256 * 1024).await?)?;
    assert_eq!(saved.project_id.as_ref(), project_id);
    let mut expected = default.clone();
    expected.steps.iter_mut().find(|step| step.status_key == "running").unwrap().handoff =
        request.handoff.clone();
    assert_eq!(saved.workflow, Some(expected.clone()));

    let stale = AgentSchedulerUpdateWorkflowHandoffRequest {
        handoff: TaskPoolWorkflowStepHandoffDto::KeepAssignee,
        ..request
    };
    assert_eq!(patch(&stale).await?.status(), StatusCode::CONFLICT);
    let response = router.oneshot(Request::get(&uri).body(Body::empty())?).await?;
    assert_eq!(response.status(), StatusCode::OK);
    let reloaded: AgentSchedulerTaskBoardWorkflowResponse =
        serde_json::from_slice(&axum::body::to_bytes(response.into_body(), 256 * 1024).await?)?;
    assert_eq!(reloaded.workflow.as_ref(), Some(&expected));
    assert_eq!(gateway.store.load_task_board_workflow(&context)?, Some(expected));

    let preset = task_lifecycle::store::workflow_by_id(
        agent_database::GlobalDatabase::new(gateway.store.database_path())?,
        context.scope().project_scope().tenant_scope().clone(),
        default.id.clone(),
    )
    .await?;
    assert_eq!(TaskPoolWorkflowSnapshotDto::from(preset), default);
    Ok(())
}

#[tokio::test]
async fn task_board_handoff_e2e_workflow_handoff_saved_workflow_runs_returns_reenters_and_completes() -> Result<()> {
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
                {"key":"manual-review","label":"Manual review","category":"started"},
                {"key":"done","label":"Done","category":terminal_category}],
            "steps":[{"status_key":"human","handoff":{"kind":"member","member_id":login_user}},
                {"status_key":"agent","handoff":{"kind":"agent","agent_id":"main","instructions":"Inspect evidence", "return_status_key":"human", "completion_status_key":"done"}},
                {"status_key":"manual-review","handoff":{"kind":"keep_assignee"}},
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
        assert!(first.prompt.contains(r#"{"action":"complete"}"#));
        assert!(first.prompt.contains(r#"{"action":"return"}"#));
        // Sorting/repeated moves must not create another entry or consume ownership.
        move_step(&gateway, &context, "agent").await?;
        let before = gateway.store.load_task(&context, &first.task_id)?.unwrap();
        assert_eq!(before.metadata["task_board.entry_revision"], 2);
        actions.send(StepAction::Finish)?;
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
        actions.send(StepAction::Return)?;
        finished(&gateway, &context, &second.run_id).await?;
        let returned = gateway.task_board_status("project".into(), context.clone()).await?;
        assert_eq!(returned.tasks[0].status_key, "human");
        assert_eq!(returned.tasks[0].read_model.assignee.as_deref(), Some(login_user));
        assert_eq!(returned.tasks[0].status, Some(AgentTaskStatusDto::Draft));

        move_step(&gateway, &context, "agent").await?;
        let third = started(&mut rx).await?;
        assert!(owner(&gateway.store, &second).move_workflow_step(false).is_err());
        actions.send(StepAction::Complete)?;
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
async fn task_board_handoff_e2e_workflow_handoff_manual_takeover_rejects_old_run_and_isolates_scopes() -> Result<()> {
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
            {"status_key":"agent","handoff":{"kind":"agent","agent_id":"main","instructions":"Execute the assigned step","completion_status_key":"human"}}]
    }))?;
    gateway.store.save_task_board_workflow(&context, &workflow)?;
    gateway
        .create_task_scoped(context.clone(), super::cases::create_task_request("handoff"))
        .await?;
    move_step(&gateway, &context, "agent").await?;
    let running = started(&mut rx).await?;
    move_step(&gateway, &context, "human").await?;
    assert!(owner(&gateway.store, &running).move_workflow_step(false).is_err());
    actions.send(StepAction::Finish)?;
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

#[tokio::test]
async fn task_board_execution_ownership_creation_ignores_legacy_settings() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let context = owned_scheduler_context(directory.path())?;
    let gateway = StoreBackedAgentSchedulerGateway::default();
    let mut request = super::cases::create_task_request("legacy-settings");
    request.metadata = json!({
        "model": "legacy-model", "agent": "legacy-profile", "acp_agent": "codex",
        "reasoning_effort": "high", "task_board.entry_revision": 100,
        "task_board.step_execution": {"injected": true},
        "task_board.execution_agent_override": {"agent": "legacy-profile"},
    });
    let created = gateway.create_task_scoped(context.clone(), request).await?;
    let stored = gateway.store.load_task(&context, &TaskId::new(created.task_id)?)?.unwrap();
    for key in ["model", "agent", "acp_agent", "reasoning_effort", "task_board.step_execution",
        "task_board.execution_agent_override"] {
        assert!(stored.metadata.get(key).is_none(), "unexpected task execution field {key}");
        assert!(created.task.metadata.get(key).is_none(), "unexpected public field {key}");
    }
    assert_eq!(stored.metadata["task_board.entry_revision"], 1);
    Ok(())
}

#[tokio::test]
async fn task_board_execution_ownership_independent_scheduler_keeps_routing() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let context = owned_scheduler_context(directory.path())?;
    let gateway = StoreBackedAgentSchedulerGateway::default();
    let mut request = super::cases::create_task_request("independent-settings");
    request.kind = vw_api_agent_scheduler::AgentTaskKindDto::Infinite;
    request.status = Some(AgentTaskStatusDto::Draft);
    request.metadata = json!({"model": "conn/model", "agent": "main", "reasoning_effort": "high"});
    let created = gateway.create_task_scoped(context, request).await?;
    assert_eq!(created.task.metadata["model"], "conn/model");
    assert_eq!(created.task.metadata["agent"], "main");
    assert_eq!(created.task.metadata["reasoning_effort"], "high");
    assert!(created.task.metadata.get("task_board.entry_revision").is_none());
    Ok(())
}

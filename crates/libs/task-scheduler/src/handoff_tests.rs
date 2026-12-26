use crate::{
    domain::{AgentRunStatus, RunId, TaskId},
    runner::local::*,
    state_machine::AgentTaskStatus,
    store::AgentSchedulerStore,
    task_board::AgentTaskBoardService,
};
use anyhow::Result;
use serde_json::json;
use vw_api_agent_scheduler::AgentSchedulerMoveTaskPayloadDto;
use vw_api_transport::common::TimestampMs;

#[test]
fn workflow_first_agent_step_ignores_legacy_selection() -> Result<()> {
    use crate::task_board::{WORKFLOW_STEP_EXECUTION_KEY, apply_workflow_status};
    let workflow = crate::lifecycle_bridge_tests::workflow();
    let mut metadata = serde_json::Map::new();
    metadata.insert("task_board.execution_agent_override".into(), json!({"agent": "custom"}));
    metadata.insert("model".into(), json!("legacy-model"));
    apply_workflow_status(&workflow, "agent", &mut metadata)?;
    assert_eq!(metadata[WORKFLOW_STEP_EXECUTION_KEY]["entry_revision"], 1);
    assert!(!metadata.contains_key("model"));
    assert!(!metadata.contains_key("task_board.execution_agent_override"));
    apply_workflow_status(&workflow, "human", &mut metadata)?;
    assert!(!metadata.contains_key(WORKFLOW_STEP_EXECUTION_KEY));
    assert!(!metadata.contains_key("agent"));
    Ok(())
}

fn move_to(
    store: &AgentSchedulerStore,
    path: &std::path::Path,
    id: &TaskId,
    key: &str,
) -> Result<()> {
    AgentTaskBoardService::new(store)
        .move_task(
            path,
            id,
            AgentSchedulerMoveTaskPayloadDto {
                from_status_key: None,
                to_status_key: key.into(),
                to_status: None,
                order_no: None,
            },
            None,
            TimestampMs(100),
        )?
        .unwrap();
    Ok(())
}
fn setup(path: &std::path::Path) -> Result<(AgentSchedulerStore, TaskId)> {
    let store = AgentSchedulerStore::new();
    store.initialize_project(path)?;
    store.save_task_board_workflow(path, &crate::lifecycle_bridge_tests::workflow())?;
    let id = TaskId::new("handoff-task")?;
    let mut task = crate::local_runner_tests::finite_task(&id)?;
    task.status = AgentTaskStatus::Draft;
    task.metadata = json!({"task_board.status_key":"human", "assignee":"login-user"});
    store.create_task(path, task)?;
    Ok((store, id))
}
struct Executor {
    fail: bool,
    move_to_human: Option<AgentSchedulerStore>,
}
impl LocalAgentExecutor for Executor {
    fn lease_workspace(&self, request: LocalAgentWorkspaceRequest) -> Result<LocalAgentWorkspace> {
        Ok(LocalAgentWorkspace {
            slot_id: None,
            path: request.project_path.to_string_lossy().into_owned(),
            branch: None,
        })
    }
    fn execute(&self, request: LocalAgentExecutionRequest) -> Result<LocalAgentExecutionOutput> {
        assert!(request.prompt.contains("Review the evidence"));
        assert_eq!(request.agent.as_deref(), Some("main"));
        if let Some(store) = &self.move_to_human {
            move_to(store, &request.project_path, &request.task_id, "human")?;
        }
        if self.fail {
            anyhow::bail!("execution failure");
        }
        Ok(LocalAgentExecutionOutput { raw_output: "finished".into() })
    }
}
#[test]
fn local_runner_handoff_once_and_results_keep_step() -> Result<()> {
    for fail in [false, true] {
        let dir = tempfile::tempdir()?;
        let (store, id) = setup(dir.path())?;
        move_to(&store, dir.path(), &id, "agent")?;
        let executor = Executor { fail, move_to_human: None };
        let runner = LocalAgentRunner::new(&store, &executor);
        let result = runner
            .run_once(
                dir.path(),
                LocalAgentRunnerRequest { task_id: id.clone(), now_ms: TimestampMs(1000) },
            )?
            .unwrap();
        assert_eq!(
            result.run.status,
            if fail { AgentRunStatus::Failed } else { AgentRunStatus::Succeeded }
        );
        move_to(&store, dir.path(), &id, "agent")?;
        assert!(
            runner
                .start_once(
                    dir.path(),
                    LocalAgentRunnerRequest { task_id: id.clone(), now_ms: TimestampMs(2000) }
                )?
                .is_none()
        );
        let task = store.load_task(dir.path(), &id)?.unwrap();
        assert_eq!(task.metadata["task_board.status_key"], "agent");
        assert_eq!(task.metadata["task_board.entry_revision"], 1);
        assert_eq!(store.load_latest_run_for_task(dir.path(), &id)?.unwrap().attempt, 1);
        move_to(&store, dir.path(), &id, "human")?;
        assert!(
            runner
                .start_once(
                    dir.path(),
                    LocalAgentRunnerRequest { task_id: id.clone(), now_ms: TimestampMs(3000) }
                )?
                .is_none()
        );
    }
    Ok(())
}
#[test]
fn local_runner_late_result_cannot_overwrite_manual_step() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = setup(dir.path())?;
    move_to(&store, dir.path(), &id, "agent")?;
    let executor = Executor { fail: false, move_to_human: Some(store.clone()) };
    let result = LocalAgentRunner::new(&store, &executor)
        .run_once(
            dir.path(),
            LocalAgentRunnerRequest { task_id: id.clone(), now_ms: TimestampMs(1000) },
        )?
        .unwrap();
    assert_eq!(result.run.status, AgentRunStatus::Succeeded);
    let task = store.load_task(dir.path(), &id)?.unwrap();
    assert_eq!(task.metadata["task_board.status_key"], "human");
    assert_eq!(task.status, AgentTaskStatus::Draft);
    assert!(task.metadata.get("task_board.active_run_id").is_none());
    Ok(())
}
#[test]
fn local_runner_explicit_step_action_is_fenced_and_uses_configured_target() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = setup(dir.path())?;
    move_to(&store, dir.path(), &id, "agent")?;
    let run_id = RunId::new("explicit-action")?;
    store
        .claim_ready_task_run(
            dir.path(),
            crate::store::runs::ClaimReadyTaskRunRequest {
                run_id: run_id.clone(),
                task_id: id.clone(),
                lease_acquired_at_ms: TimestampMs(1000),
                lease_expires_at_ms: Some(TimestampMs(2000)),
            },
        )?
        .unwrap();
    store.update_task_for_run(
        dir.path(),
        &id,
        &run_id,
        Some(AgentTaskStatus::Running),
        Default::default(),
        TimestampMs(1001),
    )?;
    let task = AgentTaskBoardService::new(&store).move_running_task(
        dir.path(),
        &id,
        &run_id,
        true,
        TimestampMs(1002),
        |_| Ok(()),
    )?;
    assert_eq!(task.metadata["task_board.status_key"], "human");
    move_to(&store, dir.path(), &id, "agent")?;
    assert!(
        AgentTaskBoardService::new(&store)
            .move_running_task(dir.path(), &id, &run_id, false, TimestampMs(1003), |_| Ok(()))
            .is_err()
    );
    Ok(())
}

#[test]
fn workflow_metadata_removal_cannot_bypass_step_ownership() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = setup(dir.path())?;
    move_to(&store, dir.path(), &id, "agent")?;
    let before = store.load_task(dir.path(), &id)?.unwrap();
    for key in ["task_board.status_key", "task_board.entry_revision", "task_board.active_run_id", "agent", "acp_agent", "assignee"] {
        let patch = vw_api_agent_scheduler::AgentSchedulerTaskMetadataPatchDto {
            metadata_remove_keys: vec![key.into()], ..Default::default()
        };
        assert!(AgentTaskBoardService::new(&store).update_metadata(dir.path(), &id, patch, None, TimestampMs(200)).is_err());
        assert_eq!(store.load_task(dir.path(), &id)?.unwrap().metadata, before.metadata);
    }
    move_to(&store, dir.path(), &id, "human")?;
    let human = store.load_task(dir.path(), &id)?.unwrap();
    assert!(human.metadata.get("task_board.step_instructions").is_none());
    Ok(())
}

#[test]
fn acp_native_13_handoff_reentry_replaces_snapshot_and_fences_stale_writes() -> Result<()> {
    use crate::task_board::workflow_step_execution;
    use vw_api_task::TaskPoolWorkflowStepHandoffDto;
    let dir = tempfile::tempdir()?;
    let path = dir.path();
    let (store, id) = setup(path)?;
    let mut workflow = crate::lifecycle_bridge_tests::workflow();
    for backend in ["codex", "custom"] {
        let step = workflow.steps.iter_mut().find(|step| step.status_key == "agent").unwrap();
        let TaskPoolWorkflowStepHandoffDto::Agent { execution, .. } = &mut step.handoff else {
            panic!("expected agent step")
        };
        let selection =
            json!({"backend":backend,"values":[{"address":"model","value":"same/model"}]});
        *execution = Some(serde_json::from_value(json!({
            "acp_model_source":"cli_local","acp_native_selection":selection
        }))?);
        store.save_task_board_workflow(path, &workflow)?;
        move_to(&store, path, &id, "agent")?;
        let task = store.load_task(path, &id)?.unwrap();
        let snapshot = workflow_step_execution(&task)?.unwrap();
        let TaskPoolWorkflowStepHandoffDto::Agent { execution: Some(options), .. } =
            snapshot.handoff
        else {
            panic!("expected saved execution")
        };
        assert_eq!(serde_json::to_value(options.acp_native_selection)?, selection);
        assert!(task.metadata.get("acp_native_selection").is_none());
        let executor = Executor { fail: false, move_to_human: None };
        let outcome = LocalAgentRunner::new(&store, &executor)
            .run_once(
                path,
                LocalAgentRunnerRequest {
                    task_id: id.clone(),
                    now_ms: TimestampMs(if backend == "codex" { 1000 } else { 2000 }),
                },
            )?
            .expect("recorded agent step runs");
        assert_eq!(outcome.run.status, AgentRunStatus::Succeeded);
        move_to(&store, path, &id, "human")?;
        let human = store.load_task(path, &id)?.unwrap();
        assert!(workflow_step_execution(&human)?.is_none());
        assert!(
            store
                .transition_task_status_with_metadata(
                    path,
                    &id,
                    AgentTaskStatus::Queued,
                    task.metadata,
                    TimestampMs(200)
                )
                .is_err()
        );
    }
    move_to(&store, path, &id, "done")?;
    let done = store.load_task(path, &id)?.unwrap();
    assert!(workflow_step_execution(&done)?.is_none());
    assert!(done.metadata.get("acp_native_selection").is_none());
    Ok(())
}

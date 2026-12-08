//! 测试任务存储的状态转换、周期字段、筛选和任务板投影。
//! 跨后端断言覆盖有限与周期任务，并验证错误更新不会改变原记录。

use std::path::Path;

use anyhow::Result;
use serde_json::json;
use vw_api_agent_scheduler::AgentSchedulerScope;
use vw_api_transport::common::TimestampMs;
use {
    vw_api_transport::id::ProjectId, vw_api_transport::id::ProjectScope,
    vw_api_transport::id::TenantScope,
};

use super::domain::{AgentSchedulerContext, AssigneeId, RunId, TaskId, TeamId};
use super::state_machine::{AgentTaskKind, AgentTaskStatus};
use super::store::AgentSchedulerStore;
use super::store::artifacts::RecordTaskArtifactRequest;
use super::store::logs::{AgentSchedulerWorkspaceContext, AppendAgentTaskLogRequest};
use super::store::runs::ClaimTaskRunRequest;
use super::store::tasks::{AgentTaskBoardUpdate, AgentTaskDagNode, AgentTaskFilter, NewAgentTask};
use agent_database::GlobalDatabase;
use agent_project::store::ProjectStore;
use project_types::{Info as ProjectInfo, TimeInfo as ProjectTimeInfo};

#[test]
fn agent_scheduler_task_graph_isolated_by_full_scope() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let store = AgentSchedulerStore::new();
    let scope_a = scheduler_context(temp_dir.path(), "platform-a", "company-a", "project")?;
    let scope_b = scheduler_context(temp_dir.path(), "platform-b", "company-b", "project")?;
    let task_id = TaskId::new("shared-task")?;
    let run_id = RunId::new("shared-run")?;

    store.initialize_project(temp_dir.path())?;
    store.create_task(&scope_a, finite_task(task_id.as_str())?)?;
    assert!(store.load_task(&scope_b, &task_id)?.is_none());
    assert!(
        store
            .transition_task_status(
                &scope_b,
                &task_id,
                AgentTaskStatus::Dispatched,
                TimestampMs(1_001),
            )?
            .is_none()
    );

    let mut tenant_b_task = finite_task(task_id.as_str())?;
    tenant_b_task.title = "Tenant B task".to_string();
    store.create_task(&scope_b, tenant_b_task)?;
    store.transition_task_status(
        &scope_a,
        &task_id,
        AgentTaskStatus::Dispatched,
        TimestampMs(1_002),
    )?;
    assert_eq!(store.load_task(&scope_b, &task_id)?.expect("tenant B task").title, "Tenant B task");
    assert_eq!(
        store.load_task(&scope_b, &task_id)?.expect("tenant B task").status,
        AgentTaskStatus::Assigned
    );

    assert!(
        store
            .claim_task_run(
                &scope_a,
                ClaimTaskRunRequest {
                    run_id: run_id.clone(),
                    task_id: task_id.clone(),
                    lease_acquired_at_ms: TimestampMs(1_010),
                    lease_expires_at_ms: Some(TimestampMs(2_010)),
                },
            )?
            .is_some()
    );
    assert!(store.load_run(&scope_b, &run_id)?.is_none());
    assert!(
        store.heartbeat_run(&scope_b, &run_id, TimestampMs(1_020), TimestampMs(2_020))?.is_none()
    );
    assert!(
        store
            .claim_task_run(
                &scope_b,
                ClaimTaskRunRequest {
                    run_id: run_id.clone(),
                    task_id: task_id.clone(),
                    lease_acquired_at_ms: TimestampMs(1_030),
                    lease_expires_at_ms: Some(TimestampMs(2_030)),
                },
            )?
            .is_some()
    );

    store.append_task_log(
        &scope_a,
        AppendAgentTaskLogRequest {
            task_id: task_id.clone(),
            run_id: Some(run_id.clone()),
            timestamp_ms: TimestampMs(1_040),
            from_status: None,
            to_status: None,
            from_status_key: None,
            to_status_key: None,
            message: "tenant A log".to_string(),
        },
    )?;
    store.append_task_log(
        &scope_b,
        AppendAgentTaskLogRequest {
            task_id: task_id.clone(),
            run_id: Some(run_id.clone()),
            timestamp_ms: TimestampMs(1_041),
            from_status: None,
            to_status: None,
            from_status_key: None,
            to_status_key: None,
            message: "tenant B log".to_string(),
        },
    )?;
    assert_eq!(store.list_task_logs(&scope_a, &task_id)?[0].message, "tenant A log");
    assert_eq!(store.list_task_logs(&scope_b, &task_id)?[0].message, "tenant B log");

    store.record_run_workspace_context(
        &scope_a,
        &task_id,
        &run_id,
        AgentSchedulerWorkspaceContext {
            slot_id: "slot-a".to_string(),
            path: "/workspace/a".to_string(),
            branch: "agent/a".to_string(),
        },
        TimestampMs(1_050),
    )?;
    store.record_run_workspace_context(
        &scope_b,
        &task_id,
        &run_id,
        AgentSchedulerWorkspaceContext {
            slot_id: "slot-b".to_string(),
            path: "/workspace/b".to_string(),
            branch: "agent/b".to_string(),
        },
        TimestampMs(1_051),
    )?;
    assert_eq!(
        store
            .load_run_workspace_context(&scope_a, &run_id)?
            .expect("tenant A workspace")
            .workspace
            .slot_id,
        "slot-a"
    );
    assert_eq!(
        store
            .load_run_workspace_context(&scope_b, &run_id)?
            .expect("tenant B workspace")
            .workspace
            .slot_id,
        "slot-b"
    );

    store.record_task_artifact(
        &scope_a,
        RecordTaskArtifactRequest {
            task_id: task_id.clone(),
            run_id: Some(run_id.clone()),
            kind: "report".to_string(),
            name: "tenant-a".to_string(),
            path: None,
            payload: json!({}),
            created_at_ms: TimestampMs(1_060),
        },
    )?;
    store.record_task_artifact(
        &scope_b,
        RecordTaskArtifactRequest {
            task_id: task_id.clone(),
            run_id: Some(run_id),
            kind: "report".to_string(),
            name: "tenant-b".to_string(),
            path: None,
            payload: json!({}),
            created_at_ms: TimestampMs(1_061),
        },
    )?;
    assert_eq!(store.list_task_artifacts(&scope_a, &task_id)?[0].name, "tenant-a");
    assert_eq!(store.list_task_artifacts(&scope_b, &task_id)?[0].name, "tenant-b");

    Ok(())
}

#[test]
fn agent_task_store_tracks_active_finite_tasks_without_state_json() -> Result<()> {
    for_each_task_store_provider(assert_task_store_tracks_active_finite_tasks)
}

fn assert_task_store_tracks_active_finite_tasks(
    store: &AgentSchedulerStore,
    context: &AgentSchedulerContext,
) -> Result<()> {
    let project_path = context.project_path();

    store.initialize_project(context)?;
    assert!(!state_json_path(project_path).exists());

    let created = store.create_task(context, finite_task("task-finite-1")?)?;
    assert_eq!(created.id.as_str(), "task-finite-1");
    assert_eq!(created.status, AgentTaskStatus::Assigned);
    assert_eq!(created.assigned_to.as_ref().map(AssigneeId::as_str), Some("worker-a"));
    assert_eq!(created.spec_uri, "shared/tasks/task-finite-1/spec.md");
    assert_eq!(created.meta_uri, "shared/tasks/task-finite-1/meta.json");

    let loaded =
        store.load_task(context, &TaskId::new("task-finite-1")?)?.expect("created task loads");
    assert_eq!(loaded, created);

    let duplicate = store.create_task(context, finite_task("task-finite-1")?)?;
    assert_eq!(duplicate, created);

    let active = store.list_active_tasks(context, AgentTaskFilter::default())?;
    assert_eq!(active.len(), 1);

    let by_status =
        store.list_active_tasks(context, AgentTaskFilter::for_status(AgentTaskStatus::Assigned))?;
    assert_eq!(by_status, vec![created.clone()]);

    let by_worker = store
        .list_active_tasks(context, AgentTaskFilter::for_worker(AssigneeId::new("worker-a")?))?;
    assert_eq!(by_worker, vec![created.clone()]);

    let by_task = store
        .list_active_tasks(context, AgentTaskFilter::for_task(TaskId::new("task-finite-1")?))?;
    assert_eq!(by_task, vec![created.clone()]);

    let dispatched = store
        .transition_task_status(
            context,
            &TaskId::new("task-finite-1")?,
            AgentTaskStatus::Dispatched,
            TimestampMs(1_783_000_200_000),
        )?
        .expect("task still exists");
    assert_eq!(dispatched.status, AgentTaskStatus::Dispatched);

    for status in [
        AgentTaskStatus::Acknowledged,
        AgentTaskStatus::Running,
        AgentTaskStatus::Submitted,
        AgentTaskStatus::Completed,
    ] {
        store.transition_task_status(
            context,
            &TaskId::new("task-finite-1")?,
            status,
            TimestampMs(1_783_000_200_001),
        )?;
    }

    let active_after_completion = store
        .list_active_tasks(context, AgentTaskFilter::for_task(TaskId::new("task-finite-1")?))?;
    assert!(active_after_completion.is_empty());
    assert!(!state_json_path(project_path).exists());

    Ok(())
}

#[test]
fn agent_task_store_rejects_invalid_status_transition() -> Result<()> {
    for_each_task_store_provider(assert_task_store_rejects_invalid_status_transition)
}

#[test]
fn agent_task_store_rejects_empty_required_fields() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let project_path = temp_dir.path();
    let store = AgentSchedulerStore::new();

    for (field, expected) in [
        ("title", "task title must not be empty"),
        ("spec_uri", "task spec uri must not be empty"),
        ("meta_uri", "task meta uri must not be empty"),
    ] {
        let mut task = finite_task(&format!("task-invalid-{field}"))?;
        match field {
            "title" => task.title = " \t".to_string(),
            "spec_uri" => task.spec_uri = String::new(),
            "meta_uri" => task.meta_uri = "\n".to_string(),
            _ => unreachable!("all required fields are enumerated"),
        }
        let error = store
            .create_task(project_path, task)
            .expect_err("empty required task field must be rejected");
        assert!(error.to_string().contains(expected), "unexpected error: {error:#}");
    }

    Ok(())
}

#[test]
fn agent_task_store_updates_recurring_execution_and_lists_the_task() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let project_path = temp_dir.path();
    let store = AgentSchedulerStore::new();
    let task_id = TaskId::new("task-infinite-1")?;

    store.create_task(project_path, infinite_task()?)?;
    let updated = store
        .update_recurring_task_execution(
            project_path,
            &task_id,
            "2026-07-17T08:00:00Z",
            "2026-07-17T08:15:00Z",
            TimestampMs(1_783_000_200_000),
        )?
        .expect("infinite task accepts recurring execution timestamps");
    assert_eq!(updated.last_executed_at.as_deref(), Some("2026-07-17T08:00:00Z"));
    assert_eq!(updated.next_scheduled_at.as_deref(), Some("2026-07-17T08:15:00Z"));
    assert_eq!(updated.updated_at_ms, TimestampMs(1_783_000_200_000));

    let listed = store.list_tasks(project_path, AgentTaskFilter::for_task(task_id))?;
    assert_eq!(listed, vec![updated]);

    Ok(())
}

#[test]
fn agent_task_store_returns_none_for_missing_task_mutations_and_empty_meta() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let project_path = temp_dir.path();
    let store = AgentSchedulerStore::new();
    let missing = TaskId::new("task-missing")?;

    store.initialize_project(project_path)?;

    assert!(store.load_task(project_path, &missing)?.is_none());
    assert!(
        store
            .update_task_board_task(
                project_path,
                &missing,
                AgentTaskBoardUpdate {
                    title: Some("Ignored".to_string()),
                    status: Some(AgentTaskStatus::Running),
                    metadata: json!({"task_board.status_key": "doing"}),
                    updated_at_ms: TimestampMs(1_783_000_200_010),
                },
            )?
            .is_none()
    );
    assert!(
        store
            .transition_task_status(
                project_path,
                &missing,
                AgentTaskStatus::Running,
                TimestampMs(1_783_000_200_011),
            )?
            .is_none()
    );
    assert!(
        store
            .transition_task_status_with_metadata(
                project_path,
                &missing,
                AgentTaskStatus::Running,
                json!({}),
                TimestampMs(1_783_000_200_012),
            )?
            .is_none()
    );
    assert!(
        store
            .update_recurring_task_execution(
                project_path,
                &missing,
                "2026-07-17T08:00:00Z",
                "2026-07-17T08:15:00Z",
                TimestampMs(1_783_000_200_013),
            )?
            .is_none()
    );
    assert!(store.load_task_board_workflow(project_path)?.is_none());

    Ok(())
}

#[test]
fn agent_task_store_rejects_recurring_update_for_finite_task() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let project_path = temp_dir.path();
    let store = AgentSchedulerStore::new();
    let task_id = TaskId::new("task-finite-recurring")?;

    store.initialize_project(project_path)?;
    store.create_task(project_path, finite_task("task-finite-recurring")?)?;

    let error = store
        .update_recurring_task_execution(
            project_path,
            &task_id,
            "2026-07-17T08:00:00Z",
            "2026-07-17T08:15:00Z",
            TimestampMs(1_783_000_200_014),
        )
        .expect_err("finite tasks cannot record recurring execution");

    assert!(error.to_string().contains("can only be recorded for infinite task"));
    assert!(error.to_string().contains("task-finite-recurring"));
    Ok(())
}

#[test]
fn agent_task_store_rejects_empty_task_board_update_title() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let project_path = temp_dir.path();
    let store = AgentSchedulerStore::new();
    let task_id = TaskId::new("task-board-empty-title")?;

    store.initialize_project(project_path)?;
    store.create_task(
        project_path,
        board_task(
            "task-board-empty-title",
            "backlog",
            3,
            1,
            false,
            TimestampMs(1_783_000_100_000),
        )?,
    )?;

    let error = store
        .update_task_board_task(
            project_path,
            &task_id,
            AgentTaskBoardUpdate {
                title: Some("  ".to_string()),
                status: None,
                metadata: json!({"task_board.status_key": "backlog"}),
                updated_at_ms: TimestampMs(1_783_000_101_000),
            },
        )
        .expect_err("blank board titles are rejected");

    assert!(error.to_string().contains("task title must not be empty"));
    Ok(())
}

#[test]
fn agent_task_store_list_filters_apply_to_task_board_and_all_tasks() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let project_path = temp_dir.path();
    let store = AgentSchedulerStore::new();

    store.initialize_project(project_path)?;
    let mut assigned =
        board_task("task-filter-assigned", "backlog", 1, 0, false, TimestampMs(1_783_000_100_000))?;
    assigned.assigned_to = Some(AssigneeId::new("worker-filter")?);
    store.create_task(project_path, assigned)?;
    store.create_task(
        project_path,
        board_task("task-filter-other", "doing", 2, 0, false, TimestampMs(1_783_000_100_001))?,
    )?;

    let mut filter = AgentTaskFilter::for_worker(AssigneeId::new("worker-filter")?);
    filter.status = Some(AgentTaskStatus::Queued);
    filter.task_id = Some(TaskId::new("task-filter-assigned")?);
    let board = store.list_task_board_tasks(project_path, filter.clone())?;
    assert_eq!(
        board.iter().map(|task| task.id.as_str()).collect::<Vec<_>>(),
        vec!["task-filter-assigned"]
    );

    let all = store.list_tasks(project_path, filter)?;
    assert_eq!(
        all.iter().map(|task| task.id.as_str()).collect::<Vec<_>>(),
        vec!["task-filter-assigned"]
    );

    Ok(())
}

#[test]
fn agent_task_store_reports_invalid_task_board_meta_json() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let project_path = temp_dir.path();
    let store = AgentSchedulerStore::new();
    let context = scheduler_context(project_path, "platform-meta", "company-meta", "project-meta")?;

    store.initialize_project(&context)?;
    let connection = rusqlite::Connection::open(store.database_path())?;
    connection.execute(
        "INSERT INTO scheduler_meta (platform_id, company_id, project_id, key, value)
         VALUES (?1, ?2, ?3, 'task_board.workflow', '{bad json')",
        ["platform-meta", "company-meta", "project-meta"],
    )?;

    let error = store.load_task_board_workflow(&context).expect_err("invalid workflow json fails");
    assert!(error.to_string().contains("parse task board workflow"));

    Ok(())
}

#[test]
fn agent_task_store_dag_parser_rejects_invalid_domain_values() -> Result<()> {
    for (raw, expected) in [
        ("not json", "expected ident"),
        (r#"[{"task_id":"","title":"Plan","status":"queued"}]"#, "task id must not be empty"),
        (
            r#"[{"task_id":"node","title":"Plan","depends_on":[""],"status":"queued"}]"#,
            "task id must not be empty",
        ),
        (
            r#"[{"task_id":"node","title":"Plan","assigned_to":"","status":"queued"}]"#,
            "worker name must not be empty",
        ),
        (
            r#"[{"task_id":"node","title":"Plan","status":"not-a-status"}]"#,
            "unsupported agent task status",
        ),
    ] {
        let error = super::store::tasks::parse_dag_value(raw)
            .expect_err("invalid DAG values must fail")
            .to_string();
        assert!(error.contains(expected), "expected {expected:?} in {error:?}");
    }

    Ok(())
}

#[test]
fn agent_task_store_task_board_projection_handles_non_objects_and_fallback_roles() -> Result<()> {
    assert_eq!(
        super::store::tasks::task_board_projection_metadata(json!(null), AgentTaskStatus::Draft),
        json!(null)
    );

    for (status, _expected_role, expected_key) in [
        (AgentTaskStatus::Draft, "backlog", "draft"),
        (AgentTaskStatus::Revision, "review", "revision"),
        (AgentTaskStatus::Blocked, "paused", "blocked"),
        (AgentTaskStatus::Paused, "paused", "paused"),
        (AgentTaskStatus::Completed, "done", "completed"),
        (AgentTaskStatus::Failed, "failed", "failed"),
        (AgentTaskStatus::Cancelled, "archived", "cancelled"),
        (AgentTaskStatus::Archived, "archived", "archived"),
    ] {
        let metadata = super::store::tasks::task_board_projection_metadata(json!({}), status);
        assert!(metadata.get("task_board.status_role").is_none());
        assert_eq!(metadata["task_board.status_key"], expected_key);
    }

    Ok(())
}

fn assert_task_store_rejects_invalid_status_transition(
    store: &AgentSchedulerStore,
    context: &AgentSchedulerContext,
) -> Result<()> {
    store.initialize_project(context)?;
    store.create_task(context, finite_task("task-finite-2")?)?;

    let error = store
        .transition_task_status(
            context,
            &TaskId::new("task-finite-2")?,
            AgentTaskStatus::Completed,
            TimestampMs(1_783_000_200_000),
        )
        .expect_err("assigned finite task cannot complete directly");
    assert!(error.to_string().contains("assigned -> completed"));

    Ok(())
}

#[test]
fn agent_task_store_transition_updates_task_board_projection_from_status_map() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let project_path = temp_dir.path();
    let store = AgentSchedulerStore::new();
    let task_id = TaskId::new("task-board-projection")?;

    store.initialize_project(project_path)?;
    let mut task = board_task(
        "task-board-projection",
        "pending",
        1,
        0,
        false,
        TimestampMs(1_783_000_100_000),
    )?;
    task.metadata = json!({
        "task_board.status_key": "pending",
        "task_board.status_role": "queued",
        "task_board.status_key_map": {
            "queued": "pending",
            "assigned": "pending",
            "dispatched": "pending",
            "acknowledged": "pending",
            "running": "running",
            "submitted": "code_complete"
        }
    });
    store.create_task(project_path, task)?;

    for status in
        [AgentTaskStatus::Assigned, AgentTaskStatus::Dispatched, AgentTaskStatus::Acknowledged]
    {
        store.transition_task_status(
            project_path,
            &task_id,
            status,
            TimestampMs(1_783_000_100_100),
        )?;
    }
    let acknowledged = store.load_task(project_path, &task_id)?.expect("acknowledged task");
    assert_eq!(acknowledged.metadata["task_board.status_key"], "pending");
    assert_eq!(acknowledged.metadata["task_board.status_role"], "queued");

    let running = store
        .transition_task_status(
            project_path,
            &task_id,
            AgentTaskStatus::Running,
            TimestampMs(1_783_000_100_200),
        )?
        .expect("running task");
    assert_eq!(running.metadata["task_board.status_key"], "pending");
    assert_eq!(running.metadata["task_board.status_role"], "queued");

    let submitted = store
        .transition_task_status(
            project_path,
            &task_id,
            AgentTaskStatus::Submitted,
            TimestampMs(1_783_000_100_300),
        )?
        .expect("submitted task");
    assert_eq!(submitted.metadata["task_board.status_key"], "pending");
    assert_eq!(submitted.metadata["task_board.status_role"], "queued");

    Ok(())
}

#[test]
fn agent_task_store_transition_with_metadata_preserves_lifecycle_projection() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let project_path = temp_dir.path();
    let store = AgentSchedulerStore::new();
    let task_id = TaskId::new("task-board-lifecycle-projection")?;

    store.initialize_project(project_path)?;
    let mut task = finite_task("task-board-lifecycle-projection")?;
    task.status = AgentTaskStatus::Running;
    task.assigned_to = None;
    task.metadata = json!({
        "task_board.status_key": "custom_running",
        "task_board.status_role": "executing"
    });
    store.create_task(project_path, task)?;

    let updated = store
        .transition_task_status_with_metadata(
            project_path,
            &task_id,
            AgentTaskStatus::Submitted,
            json!({
                "task_board.status_key": "custom_review_ready",
                "task_board.status_role": "review_ready"
            }),
            TimestampMs(1_783_000_100_400),
        )?
        .expect("submitted task");

    assert_eq!(updated.status, AgentTaskStatus::Submitted);
    assert_eq!(updated.metadata["task_board.status_key"], "custom_running");
    assert_eq!(updated.metadata["task_board.status_role"], "review_ready");
    Ok(())
}

#[test]
fn agent_task_store_preserves_infinite_schedule_and_dependency_graph_fields() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let project_path = temp_dir.path();
    let store = AgentSchedulerStore::new();

    store.initialize_project(project_path)?;

    let infinite = store.create_task(project_path, infinite_task()?)?;
    assert_eq!(infinite.kind, AgentTaskKind::Infinite);
    assert_eq!(infinite.schedule.as_deref(), Some("*/15 * * * *"));
    assert_eq!(infinite.timezone.as_deref(), Some("Asia/Shanghai"));
    assert_eq!(infinite.next_scheduled_at.as_deref(), Some("2026-07-02T10:15:00Z"));

    let dependency_graph = store.create_task(project_path, dependency_graph_task()?)?;
    assert_eq!(dependency_graph.kind, AgentTaskKind::DependencyGraph);
    assert_eq!(dependency_graph.delegated_to_team.as_ref().map(TeamId::as_str), Some("team-alpha"));
    assert_eq!(dependency_graph.dag.len(), 2);
    assert_eq!(dependency_graph.dag[1].depends_on[0].as_str(), "node-plan");
    assert_eq!(
        dependency_graph.dag[1].assigned_to.as_ref().map(AssigneeId::as_str),
        Some("worker-ui")
    );

    Ok(())
}

#[test]
fn agent_scheduler_store_sorts_task_board_snapshot_and_filters_soft_deleted() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let project_path = temp_dir.path();
    let store = AgentSchedulerStore::new();

    store.initialize_project(project_path)?;
    for task in [
        board_task("task-doing", "doing", 2, 0, false, TimestampMs(1_783_000_100_300))?,
        board_task("task-backlog-later", "backlog", 2, 2, false, TimestampMs(1_783_000_100_200))?,
        board_task("task-backlog-first", "backlog", 1, 5, false, TimestampMs(1_783_000_100_100))?,
        board_task("task-deleted", "backlog", 0, 0, true, TimestampMs(1_783_000_100_000))?,
    ] {
        store.create_task(project_path, task)?;
    }

    let tasks = store.list_task_board_tasks(project_path, AgentTaskFilter::default())?;
    assert_eq!(
        tasks.iter().map(|task| task.id.as_str()).collect::<Vec<_>>(),
        vec!["task-backlog-first", "task-backlog-later", "task-doing"]
    );

    Ok(())
}

#[test]
fn task_board_lists_and_unarchives_legacy_archived_tasks() -> Result<()> {
    use crate::task_board::{AgentTaskBoardService, task_board_status_key, task_is_archived};

    let temp_dir = tempfile::tempdir()?;
    let project = temp_dir.path();
    let store = AgentSchedulerStore::new();
    store.initialize_project(project)?;
    let created = TimestampMs(1_783_000_100_000);
    let mut legacy = board_task("legacy-archived", "archived", 1, 0, false, created)?;
    legacy.status = AgentTaskStatus::Archived;
    legacy.metadata["task_board.previous_agent_status"] =
        json!(AgentTaskStatus::Completed.as_str());
    legacy.metadata["task_board.previous_status_key"] = json!("done");
    let id = legacy.id.clone();
    store.create_task(project, legacy)?;

    let listed = store.list_task_board_tasks(project, AgentTaskFilter::default())?;
    assert_eq!(listed.len(), 1);
    assert!(task_is_archived(&listed[0]));
    assert!(listed[0].metadata.get("task_board.archived").is_none());

    let outcome = AgentTaskBoardService::new(&store)
        .restore_task_checked(project, &id, None, TimestampMs(created.0 + 1), true, None)?
        .expect("legacy task restored");
    assert_eq!(outcome.task.status, AgentTaskStatus::Completed);
    assert_eq!(task_board_status_key(&outcome.task), "done");
    assert!(!task_is_archived(&outcome.task));
    Ok(())
}

#[test]
fn agent_scheduler_store_updates_task_board_fields_and_workflow_snapshot() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let project_path = temp_dir.path();
    let store = AgentSchedulerStore::new();
    let task_id = TaskId::new("task-board-update")?;

    store.initialize_project(project_path)?;
    store.create_task(
        project_path,
        board_task("task-board-update", "backlog", 3, 1, false, TimestampMs(1_783_000_100_000))?,
    )?;

    let updated = store
        .update_task_board_task(
            project_path,
            &task_id,
            super::store::tasks::AgentTaskBoardUpdate {
                title: Some("Updated board task".to_string()),
                status: Some(AgentTaskStatus::Running),
                metadata: json!({
                    "task_board.status_key": "doing",
                    "priority": 1,
                    "order_no": 0
                }),
                updated_at_ms: TimestampMs(1_783_000_101_000),
            },
        )?
        .expect("updated task");
    assert_eq!(updated.title, "Updated board task");
    assert_eq!(updated.status, AgentTaskStatus::Running);
    assert_eq!(updated.metadata["task_board.status_key"], "doing");
    assert_eq!(updated.updated_at_ms, TimestampMs(1_783_000_101_000));

    let workflow = {
        let statuses: Vec<vw_api_task::TaskPoolWorkflowStatusDto> =
            vec![vw_api_task::TaskPoolWorkflowStatusDto {
                key: "doing".to_string(),
                label: "Doing".to_string(),
                enabled: true,
                category: vw_api_task::TaskPoolWorkflowStatusCategoryDto::Started,
            }];
        vw_api_task::TaskPoolWorkflowSnapshotDto {
            id: "custom_flow".to_string(),
            label: "Custom Flow".to_string(),
            initial_status_key: statuses
                .first()
                .map(|status| status.key.clone())
                .unwrap_or_default(),
            steps: statuses
                .iter()
                .map(|status| vw_api_task::TaskPoolWorkflowStepDto {
                    status_key: status.key.clone(),
                    handoff: vw_api_task::TaskPoolWorkflowStepHandoffDto::KeepAssignee,
                })
                .collect(),
            statuses,
        }
    };
    store.save_task_board_workflow(project_path, &workflow)?;
    assert_eq!(store.load_task_board_workflow(project_path)?, Some(workflow));

    Ok(())
}

#[test]
fn agent_scheduler_store_does_not_invent_failed_retry_transition() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let project_path = temp_dir.path();
    let store = AgentSchedulerStore::new();
    store.initialize_project(project_path)?;
    let workflow = {
        let statuses: Vec<vw_api_task::TaskPoolWorkflowStatusDto> = vec![
            vw_api_task::TaskPoolWorkflowStatusDto {
                key: "failed".to_string(),
                label: "Failed".to_string(),
                enabled: true,
                category: vw_api_task::TaskPoolWorkflowStatusCategoryDto::Started,
            },
            vw_api_task::TaskPoolWorkflowStatusDto {
                key: "pending".to_string(),
                label: "Pending".to_string(),
                enabled: true,
                category: vw_api_task::TaskPoolWorkflowStatusCategoryDto::Unstarted,
            },
        ];
        vw_api_task::TaskPoolWorkflowSnapshotDto {
            id: "dev_lifecycle".to_string(),
            label: "Development Lifecycle".to_string(),
            initial_status_key: statuses
                .first()
                .map(|status| status.key.clone())
                .unwrap_or_default(),
            steps: statuses
                .iter()
                .map(|status| vw_api_task::TaskPoolWorkflowStepDto {
                    status_key: status.key.clone(),
                    handoff: vw_api_task::TaskPoolWorkflowStepHandoffDto::KeepAssignee,
                })
                .collect(),
            statuses,
        }
    };

    store.save_task_board_workflow(project_path, &workflow)?;
    let connection = rusqlite::Connection::open(store.database_path())?;
    connection.execute(
        "UPDATE scheduler_meta SET value = ?1
         WHERE key = 'task_board.workflow'",
        [serde_json::to_string(&workflow)?],
    )?;
    drop(connection);

    let loaded =
        store.load_task_board_workflow(project_path)?.expect("stored workflow should load");
    assert_eq!(loaded, workflow, "loading a step workflow must not invent transitions");

    Ok(())
}

#[test]
fn agent_scheduler_store_keeps_existing_retry_and_non_failed_workflow_statuses() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let project_path = temp_dir.path();
    let store = AgentSchedulerStore::new();
    store.initialize_project(project_path)?;
    let workflow = {
        let statuses: Vec<vw_api_task::TaskPoolWorkflowStatusDto> = vec![
            vw_api_task::TaskPoolWorkflowStatusDto {
                key: "failed-with-retry".to_string(),
                label: "Failed with retry".to_string(),
                enabled: true,
                category: vw_api_task::TaskPoolWorkflowStatusCategoryDto::Started,
            },
            vw_api_task::TaskPoolWorkflowStatusDto {
                key: "failed-terminal".to_string(),
                label: "Failed terminal".to_string(),
                enabled: true,
                category: vw_api_task::TaskPoolWorkflowStatusCategoryDto::Started,
            },
            vw_api_task::TaskPoolWorkflowStatusDto {
                key: "queued".to_string(),
                label: "Queued".to_string(),
                enabled: true,
                category: vw_api_task::TaskPoolWorkflowStatusCategoryDto::Unstarted,
            },
        ];
        vw_api_task::TaskPoolWorkflowSnapshotDto {
            id: "no_repair_needed".to_string(),
            label: "No repair needed".to_string(),
            initial_status_key: statuses
                .first()
                .map(|status| status.key.clone())
                .unwrap_or_default(),
            steps: statuses
                .iter()
                .map(|status| vw_api_task::TaskPoolWorkflowStepDto {
                    status_key: status.key.clone(),
                    handoff: vw_api_task::TaskPoolWorkflowStepHandoffDto::KeepAssignee,
                })
                .collect(),
            statuses,
        }
    };

    store.save_task_board_workflow(project_path, &workflow)?;
    let loaded =
        store.load_task_board_workflow(project_path)?.expect("stored workflow should load");

    assert_eq!(loaded, workflow, "loading must retain the configured steps exactly");
    Ok(())
}

fn finite_task(id: &str) -> Result<NewAgentTask> {
    Ok(NewAgentTask {
        id: TaskId::new(id)?,
        title: "Implement focused scheduler storage".to_string(),
        kind: AgentTaskKind::Finite,
        status: AgentTaskStatus::Assigned,
        spec_uri: format!("shared/tasks/{id}/spec.md"),
        meta_uri: format!("shared/tasks/{id}/meta.json"),
        assigned_to: Some(AssigneeId::new("worker-a")?),
        team_id: None,
        room_id: Some("!worker-room:example.test".to_string()),
        project_room_id: Some("!project-room:example.test".to_string()),
        delegated_to_team: None,
        schedule: None,
        timezone: None,
        next_scheduled_at: None,
        last_executed_at: None,
        dag: Vec::new(),
        metadata: json!({"source": "test"}),
        created_at_ms: TimestampMs(1_783_000_100_000),
    })
}

fn board_task(
    id: &str,
    status_key: &str,
    priority: u32,
    order_no: i64,
    deleted: bool,
    created_at_ms: TimestampMs,
) -> Result<NewAgentTask> {
    Ok(NewAgentTask {
        id: TaskId::new(id)?,
        title: format!("Board task {id}"),
        kind: AgentTaskKind::Finite,
        status: AgentTaskStatus::Queued,
        spec_uri: format!("shared/tasks/{id}/spec.md"),
        meta_uri: format!("shared/tasks/{id}/meta.json"),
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
        metadata: json!({
            "task_board.status_key": status_key,
            "task_board.deleted": deleted,
            "priority": priority,
            "order_no": order_no
        }),
        created_at_ms,
    })
}

fn infinite_task() -> Result<NewAgentTask> {
    Ok(NewAgentTask {
        id: TaskId::new("task-infinite-1")?,
        title: "Monitor project queue".to_string(),
        kind: AgentTaskKind::Infinite,
        status: AgentTaskStatus::Active,
        spec_uri: "shared/tasks/task-infinite-1/spec.md".to_string(),
        meta_uri: "shared/tasks/task-infinite-1/meta.json".to_string(),
        assigned_to: Some(AssigneeId::new("worker-monitor")?),
        team_id: None,
        room_id: Some("!monitor-room:example.test".to_string()),
        project_room_id: None,
        delegated_to_team: None,
        schedule: Some("*/15 * * * *".to_string()),
        timezone: Some("Asia/Shanghai".to_string()),
        next_scheduled_at: Some("2026-07-02T10:15:00Z".to_string()),
        last_executed_at: None,
        dag: Vec::new(),
        metadata: json!({"source": "test"}),
        created_at_ms: TimestampMs(1_783_000_100_000),
    })
}

fn dependency_graph_task() -> Result<NewAgentTask> {
    Ok(NewAgentTask {
        id: TaskId::new("task-team-1")?,
        title: "Ship team feature".to_string(),
        kind: AgentTaskKind::DependencyGraph,
        status: AgentTaskStatus::Queued,
        spec_uri: "shared/tasks/task-team-1/spec.md".to_string(),
        meta_uri: "shared/tasks/task-team-1/meta.json".to_string(),
        assigned_to: Some(AssigneeId::new("leader-a")?),
        team_id: Some(TeamId::new("team-alpha")?),
        room_id: Some("!leader-room:example.test".to_string()),
        project_room_id: Some("!project-room:example.test".to_string()),
        delegated_to_team: Some(TeamId::new("team-alpha")?),
        schedule: None,
        timezone: None,
        next_scheduled_at: None,
        last_executed_at: None,
        dag: vec![
            AgentTaskDagNode {
                task_id: TaskId::new("node-plan")?,
                title: "Plan work".to_string(),
                depends_on: Vec::new(),
                assigned_to: Some(AssigneeId::new("leader-a")?),
                status: AgentTaskStatus::Queued,
            },
            AgentTaskDagNode {
                task_id: TaskId::new("node-ui")?,
                title: "Build UI".to_string(),
                depends_on: vec![TaskId::new("node-plan")?],
                assigned_to: Some(AssigneeId::new("worker-ui")?),
                status: AgentTaskStatus::Queued,
            },
        ],
        metadata: json!({"source": "test"}),
        created_at_ms: TimestampMs(1_783_000_100_000),
    })
}

fn scheduler_context(
    project_path: &Path,
    platform_id: &str,
    company_id: &str,
    project_id: &str,
) -> Result<AgentSchedulerContext> {
    let tenant = TenantScope::new(platform_id, company_id)?;
    let project = ProjectScope::new(tenant, ProjectId::from(project_id))?;
    AgentSchedulerContext::new(AgentSchedulerScope::new(project), project_path)
}

fn state_json_path(project_path: &Path) -> std::path::PathBuf {
    project_path.join("state.json")
}

// 跨后端复用任务状态与筛选断言，避免只在单一数据库实现上成立。
fn for_each_task_store_provider(
    mut check: impl FnMut(&AgentSchedulerStore, &AgentSchedulerContext) -> Result<()>,
) -> Result<()> {
    let sqlite_home = tempfile::tempdir()?;
    let sqlite_project = sqlite_home.path().join("project");
    let sqlite_database = GlobalDatabase::for_home(sqlite_home.path())?;
    let (sqlite_store, sqlite_context) = scheduler_store_fixture(sqlite_database, &sqlite_project)?;
    check(&sqlite_store, &sqlite_context)?;

    let postgres_fixture = agent_database::test_support::postgres_test_database!();
    let postgres_project = tempfile::tempdir()?;
    let (postgres_store, postgres_context) =
        scheduler_store_fixture(postgres_fixture.database().clone(), postgres_project.path())?;
    check(&postgres_store, &postgres_context)?;
    postgres_fixture.cleanup()
}

#[test]
fn task_copy_creates_a_new_tree_and_reciprocal_issue_links_atomically() -> Result<()> {
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskAttachmentDto, AgentSchedulerTaskBoardCreateDetailsDto,
        AgentSchedulerTaskChangeField as Field, AgentSchedulerTaskChangeValue as Value,
        AgentSchedulerTaskDetailActivity as Activity, AgentSchedulerTaskIssueLink,
    };
    use vw_api_transport::id::UserId;

    use crate::lifecycle_bridge::builtin_task_workflow_snapshot;
    use crate::store::tasks::StoredAgentTask;
    use crate::task_board::AgentTaskBoardService;
    use crate::task_board::detail::{COLLABORATION_KEY, CREATOR_KEY};

    for_each_task_store_provider(|store, context| {
        let project = context.scope().project_scope();
        let copier = UserId::new("copying-member")?;
        let tenant = project.tenant_scope().clone().with_user_id(copier.clone());
        let copy_context = AgentSchedulerContext::new(
            AgentSchedulerScope::new(ProjectScope::new(tenant, project.project_id().clone())?),
            context.project_path(),
        )?;
        let ancestor = store.create_task(context, finite_task("ancestor")?)?;
        let create = |id: &str, parent: &TaskId| -> Result<StoredAgentTask> {
            let mut task = finite_task(id)?;
            task.title = id.to_owned();
            task.metadata = json!({ (CREATOR_KEY): "original-member", "prompt": "![image](attachment:image)" });
            let details = AgentSchedulerTaskBoardCreateDetailsDto {
                parent_task_id: Some(parent.as_str().to_owned()),
                subtask_phase: Some(2),
                ..Default::default()
            };
            Ok(store.create_task_with_board_details(context, task, Some(details))?.0)
        };
        let source = create("source", &ancestor.id)?;
        let child = create("child", &source.id)?;
        let grandchild = create("grandchild", &child.id)?;
        let workflow = builtin_task_workflow_snapshot();
        let now = TimestampMs(source.created_at_ms.0 + 1);
        let attachment = AgentSchedulerTaskAttachmentDto { id: "image".into(), name: "image.png".into(), size_bytes: 3 };
        assert!(store.write_task_attachment(context, &child.id, &attachment, b"img", now)?);

        let request = uuid::Uuid::new_v4();
        let (copied, created) = store.copy_task_tree(&copy_context, &source.id, request, &workflow, now)?
            .expect("source task");
        assert!(created);
        assert_eq!(copied.len(), 3);
        let [root, copied_child, copied_grandchild] = copied.as_slice() else { unreachable!() };
        let service = AgentTaskBoardService::new(store);
        let detail = |id: &TaskId| -> Result<_> { Ok(service.task_detail(context, id)?.expect("task detail")) };
        let issue_link = |id: &TaskId| AgentSchedulerTaskIssueLink::Task { task_id: id.as_str().to_owned(), project_id: None };
        for task in &copied {
            assert_eq!(detail(&task.id)?.created_by.as_deref(), Some(copier.as_ref()));
            assert_eq!(task.created_at_ms, now);
        }
        let root_detail = detail(&root.id)?;
        assert!(root_detail.parent_task_id.is_none());
        assert!(root_detail.duplicate_of_task_id.is_none());
        assert!(root_detail.subtask_phase.is_none());
        assert_eq!(root_detail.collaboration.issue_links, vec![issue_link(&source.id)]);
        assert_eq!(detail(&source.id)?.collaboration.issue_links, vec![issue_link(&root.id)]);
        assert_eq!(detail(&source.id)?.parent_task_id.as_deref(), Some(ancestor.id.as_str()));
        assert_eq!(detail(&child.id)?.parent_task_id.as_deref(), Some(source.id.as_str()));
        assert_eq!(detail(&copied_child.id)?.parent_task_id.as_deref(), Some(root.id.as_str()));
        assert_eq!(detail(&copied_child.id)?.subtask_phase, Some(2));
        assert_eq!(detail(&copied_grandchild.id)?.parent_task_id.as_deref(), Some(copied_child.id.as_str()));
        assert_eq!(detail(&grandchild.id)?.parent_task_id.as_deref(), Some(child.id.as_str()));
        assert_eq!(store.read_task_attachment(context, &copied_child.id, "image")?.as_deref(), Some(b"img".as_slice()));
        let (retried, created) = store.copy_task_tree(&copy_context, &source.id, request, &workflow, now)?
            .expect("saved copy request");
        assert!(!created);
        assert_eq!(retried, copied);
        let logs = store.list_task_logs(context, &source.id)?;
        assert_eq!(logs.len(), 2);
        let link_log = logs[1].field_changes.as_ref().unwrap();
        assert_eq!(link_log.author, copier.as_ref());
        assert_eq!(link_log.changes.len(), 1);
        assert_eq!(link_log.changes[0].field, Field::IssueLinks);
        assert_eq!(link_log.changes[0].from, None);
        assert_eq!(link_log.changes[0].to, Some(Value::Content));
        assert_eq!(
            link_log.activity,
            Some(Activity::TaskCopied { task_id: root.id.as_str().into() }),
        );

        let before = store.list_tasks(context, AgentTaskFilter::default())?.len();
        let events_before = store.list_events_after(context, None, 100)?.len();
        store.edit_task_board_task(context, &source.id, Default::default(), |task| {
            let mut metadata = task.metadata.clone();
            metadata[COLLABORATION_KEY]["issue_links"] = json!((0..100).map(|index| {
                AgentSchedulerTaskIssueLink::Web {
                    url: format!("https://example.test/{index}"),
                    title: "Link".to_owned(),
                    note: String::new(),
                }
            }).collect::<Vec<_>>());
            Ok(AgentTaskBoardUpdate { title: None, status: None, metadata, updated_at_ms: now })
        })?;
        let failed = store.copy_task_tree(&copy_context, &source.id, uuid::Uuid::new_v4(), &workflow, now);
        assert!(failed.unwrap_err().is::<crate::store::tasks::TaskBoardCreateInputError>());
        assert_eq!(store.list_tasks(context, AgentTaskFilter::default())?.len(), before);
        assert_eq!(store.list_events_after(context, None, 100)?.len(), events_before);
        assert_eq!(detail(&source.id)?.collaboration.issue_links.len(), 100);
        Ok(())
    })
}

#[test]
fn numbered_task_creation_is_sequential_and_retries_reuse_the_number() -> Result<()> {
    for_each_task_store_provider(|store, context| {
        let mut legacy = finite_task("T20261203.0001")?;
        legacy.title = "Legacy task".to_string();
        store.create_task(context, legacy)?;
        store.create_task(context, finite_task("ISSUE-1")?)?;
        let request = || {
            let mut task = finite_task("client-request")?;
            task.spec_uri = "task-board/client-request/spec.md".to_string();
            Ok::<_, anyhow::Error>(task)
        };

        let (first, created) = store.create_task_with_numbering(context, request()?, None, true)?;
        assert!(created);
        assert_eq!(first.id.as_str(), "ISSUE-2");
        assert_eq!(first.spec_uri, "task-board/ISSUE-2/spec.md");

        let (retried, created) = store.create_task_with_numbering(context, request()?, None, true)?;
        assert!(!created);
        assert_eq!(retried.id, first.id);
        let (second, created) = store.create_task_with_numbering(
            context, finite_task("another-request")?, None, true,
        )?;
        assert!(created);
        assert_eq!(second.id.as_str(), "ISSUE-3");
        assert!(store.load_task(context, &TaskId::new("T20261203.0001")?)?.is_some());
        Ok(())
    })
}

#[test]
fn task_attachments_keep_binary_content_scoped_to_the_task() -> Result<()> {
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskAttachmentDto, AgentSchedulerTaskDetailActivity as Activity,
        MAX_TASK_ATTACHMENTS,
    };

    for_each_task_store_provider(|store, context| {
        let task_id = TaskId::new("task-with-attachment")?;
        let other_id = TaskId::new("other-task")?;
        store.create_task(context, finite_task(task_id.as_str())?)?;
        store.create_task(context, finite_task(other_id.as_str())?)?;

        let content = [0, 255, 12, 0];
        let mut attachment = AgentSchedulerTaskAttachmentDto {
            id: "attachment-0".into(),
            name: "附件.bin".into(),
            size_bytes: content.len() as i64,
        };
        assert!(store.write_task_attachment(context, &task_id, &attachment, &content, TimestampMs(10))?);
        assert_eq!(store.list_task_attachments(context, &task_id)?, vec![attachment.clone()]);
        assert_eq!(store.read_task_attachment(context, &task_id, &attachment.id)?, Some(content.to_vec()));
        assert!(store.read_task_attachment(context, &other_id, &attachment.id)?.is_none());

        for number in 1..MAX_TASK_ATTACHMENTS {
            attachment.id = format!("attachment-{number}");
            assert!(store.write_task_attachment(context, &task_id, &attachment, &content, TimestampMs(11))?);
        }
        attachment.id = "over-limit".into();
        assert!(!store.write_task_attachment(context, &task_id, &attachment, &content, TimestampMs(12))?);
        assert_eq!(store.list_task_attachments(context, &task_id)?.len(), MAX_TASK_ATTACHMENTS);

        store.delete_task_attachment(context, &task_id, "attachment-0", TimestampMs(13))?;
        store.delete_task_attachment(context, &task_id, "attachment-0", TimestampMs(14))?;
        let logs = store.list_task_logs(context, &task_id)?;
        assert_eq!(logs.len(), MAX_TASK_ATTACHMENTS + 1);
        for log in &logs[..MAX_TASK_ATTACHMENTS] {
            assert_eq!(
                log.field_changes.as_ref().unwrap().activity,
                Some(Activity::AttachmentAdded),
            );
        }
        assert_eq!(
            logs[MAX_TASK_ATTACHMENTS].field_changes.as_ref().unwrap().activity,
            Some(Activity::AttachmentRemoved),
        );

        store.edit_task_board_task(context, &task_id, Default::default(), |task| {
            let mut metadata = task.metadata.clone();
            metadata["task_board.deleted"] = json!(true);
            Ok(AgentTaskBoardUpdate {
                title: None,
                status: None,
                metadata,
                updated_at_ms: task.updated_at_ms,
            })
        })?;
        assert!(store.read_task_attachment(context, &task_id, "attachment-1")?.is_none());
        Ok(())
    })
}

#[test]
fn issue_links_store_scoped_tasks_and_safe_web_urls() -> Result<()> {
    use crate::task_board::AgentTaskBoardService;
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskChangeField as Field, AgentSchedulerTaskChangeValue as Value,
        AgentSchedulerTaskDetailChange as Change, AgentSchedulerTaskIssueLink as Link,
    };

    for_each_task_store_provider(|store, context| {
        let source = TaskId::new("issue-link-source")?;
        let target = TaskId::new("issue-link-target")?;
        for id in [&source, &target] {
            store.create_task(context, finite_task(id.as_str())?)?;
        }
        let service = AgentTaskBoardService::new(store);
        let save = |change| {
            service.change_task_detail(context, &source, "member", change, None, TimestampMs(11))
        };
        let links = || {
            service
                .task_detail(context, &source)
                .map(|detail| detail.unwrap().collaboration.issue_links)
        };
        let task = |id: &str| Link::Task { task_id: id.into(), project_id: None };
        let web = |url: &str| Link::Web {
            url: url.into(),
            title: "发布说明".into(),
            note: "第二版".into(),
        };
        assert!(links()?.is_empty());
        assert!(save(Change::AddIssueLink { link: task(source.as_str()) }).is_err());
        assert!(save(Change::AddIssueLink { link: task("missing") }).is_err());
        for url in ["file:///tmp/note", "javascript:alert(1)", "https://user@example.com"] {
            assert!(save(Change::AddIssueLink { link: web(url) }).is_err());
        }
        assert!(links()?.is_empty());

        let related = task(target.as_str());
        let webpage = web("https://example.com/");
        save(Change::AddIssueLink { link: related.clone() })?;
        save(Change::AddIssueLink { link: web("  https://example.com  ") })?;
        save(Change::AddIssueLink { link: webpage.clone() })?;
        assert_eq!(links()?, vec![related, webpage.clone()]);

        save(Change::RemoveIssueLink { link: webpage.clone() })?;
        save(Change::RemoveIssueLink { link: webpage })?;
        assert_eq!(links()?, vec![task(target.as_str())]);
        let pull = "https://example.test/team/project/pull/12";
        for _ in 0..2 {
            save(Change::LinkPullRequest { url: pull.into() })?;
        }
        for _ in 0..2 {
            save(Change::UnlinkPullRequest { url: pull.into() })?;
        }
        let changes = store.list_task_logs(context, &source)?.into_iter()
            .flat_map(|log| log.field_changes.unwrap().changes)
            .map(|change| (change.field, change.from, change.to))
            .collect::<Vec<_>>();
        assert_eq!(changes, vec![
            (Field::IssueLinks, None, Some(Value::Content)),
            (Field::IssueLinks, None, Some(Value::Content)),
            (Field::IssueLinks, Some(Value::Content), None),
            (Field::PullRequests, None, Some(Value::Content)),
            (Field::PullRequests, Some(Value::Content), None),
        ]);
        assert!(store.list_task_logs(context, &target)?.is_empty());
        Ok(())
    })
}

#[test]
fn issue_links_distinguish_projects_without_crossing_tenants() -> Result<()> {
    use crate::task_board::AgentTaskBoardService;
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskDetailChange as Change, AgentSchedulerTaskIssueLink as Link,
    };

    let directory = tempfile::tempdir()?;
    let store = AgentSchedulerStore::new_for_tests()?;
    let source = scheduler_context(directory.path(), "link-test", "source-tenant", "source")?;
    let target = scheduler_context(
        &directory.path().join("target"), "link-test", "source-tenant", "target",
    )?;
    let foreign = scheduler_context(
        &directory.path().join("foreign"), "link-test", "other-tenant", "target",
    )?;
    let id = TaskId::new("ISSUE-1")?;
    store.create_task(&source, finite_task(id.as_str())?)?;
    store.create_task(&target, finite_task(id.as_str())?)?;
    store.create_task(&foreign, finite_task("foreign-only")?)?;

    let service = AgentTaskBoardService::new(&store);
    let save = |change| {
        service.change_task_detail(&source, &id, "member", change, None, TimestampMs(11))
    };
    let linked_task = |task_id: &str, project: &str| Link::Task {
        task_id: task_id.into(),
        project_id: Some(ProjectId::from(project)),
    };
    assert!(save(Change::AddIssueLink { link: linked_task(id.as_str(), "source") }).is_err());
    assert!(save(Change::AddIssueLink { link: linked_task("foreign-only", "target") }).is_err());

    let link = linked_task(id.as_str(), "target");
    save(Change::AddIssueLink { link: link.clone() })?;
    let (detail, _) = save(Change::AddIssueLink { link: link.clone() })?.unwrap();
    assert_eq!(detail.collaboration.issue_links, vec![link.clone()]);
    let (detail, _) = save(Change::RemoveIssueLink { link })?.unwrap();
    assert!(detail.collaboration.issue_links.is_empty());
    Ok(())
}

#[test]
fn task_work_log_persists_in_existing_collaboration() -> Result<()> {
    use crate::task_board::AgentTaskBoardService;
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskDetailActivity as Activity, AgentSchedulerTaskDetailChange as Change,
        AgentSchedulerTaskRemainingAdjustment as Adjustment, AgentSchedulerTaskWorkLogChange as LogChange,
    };

    for_each_task_store_provider(|store, context| {
        let task = TaskId::new("work-log-task")?;
        store.create_task(context, finite_task(task.as_str())?)?;
        let service = AgentTaskBoardService::new(store);
        let author = context.scope().project_scope().user_id().as_ref();
        let start = TimestampMs(1_700_000_000_000);
        let end = TimestampMs(start.0 + 60 * 60 * 1000);
        let save = |change| service.change_task_detail(context, &task, author, change, None, end);

        let detail = service.task_detail(context, &task)?.unwrap();
        assert!(detail.collaboration.time_tracking.is_empty());
        save(Change::SetTimeTracking {
            expected_revision: 0,
            started_at_ms: Some(start),
            ended_at_ms: Some(end),
            estimate_minutes: Some(120),
            estimate_second_remainder: 5,
            remaining_minutes_override: None,
            remaining_second_remainder: 0,
        })?;
        let log = LogChange {
            id: "work-1".into(),
            expected_revision: None,
            started_at_ms: start,
            spent_minutes: 60,
            spent_second_remainder: 3,
            description: "实现任务".into(),
            remaining: Adjustment::Auto,
        };
        save(Change::SaveWorkLog { log: log.clone() })?;
        save(Change::SaveWorkLog { log: log.clone() })?;
        save(Change::SetDueDate { date: Some("2026-12-03".into()) })?;
        let tracking = service.task_detail(context, &task)?.unwrap().collaboration.time_tracking;
        assert_eq!(tracking.started_at_ms, Some(start));
        assert_eq!(tracking.ended_at_ms, Some(end));
        assert_eq!(tracking.spent_minutes(), 60);
        assert_eq!(tracking.spent_seconds(), 3603);
        assert_eq!(tracking.remaining_minutes(), Some(60));
        assert_eq!(tracking.remaining_seconds(), Some(3602));
        assert_eq!(tracking.work_logs.len(), 1);
        assert!(tracking.work_logs[0].can_manage);
        save(Change::SaveWorkLog { log: LogChange { expected_revision: Some(1), ..log.clone() } })?;
        save(Change::SaveWorkLog { log: LogChange {
            expected_revision: Some(1), description: "实现并验证任务".into(), ..log.clone()
        } })?;
        service.archive_task(context, &task, None, end)?.unwrap();
        let entries = store.list_work_logs(context, start, end, false)?;
        assert_eq!(entries.len(), 1);
        assert!(entries[0].archived);
        assert!(save(Change::SaveWorkLog {
            log: LogChange { expected_revision: Some(2), ..log },
        })
        .is_err());
        assert!(save(Change::DeleteWorkLog { id: "work-1".into(), expected_revision: 1 }).is_err());
        assert!(service
            .change_task_detail(
                context,
                &task,
                "another-user",
                Change::DeleteWorkLog { id: "work-1".into(), expected_revision: 2 },
                None,
                end,
            )
            .is_err());
        for _ in 0..2 {
            save(Change::DeleteWorkLog { id: "work-1".into(), expected_revision: 2 })?;
        }
        assert!(service.task_detail(context, &task)?.unwrap().collaboration.time_tracking.work_logs.is_empty());
        assert!(store.list_work_logs(context, start, end, false)?.is_empty());
        let activities = store.list_task_logs(context, &task)?.into_iter()
            .filter_map(|log| log.field_changes.and_then(|details| details.activity))
            .collect::<Vec<_>>();
        assert_eq!(activities, vec![
            Activity::WorkLogAdded { work_log_id: "work-1".into() },
            Activity::WorkLogEdited,
            Activity::WorkLogDeleted,
        ]);
        Ok(())
    })
}

#[test]
fn task_work_log_records_each_agent_run_once_without_changing_human_totals() -> Result<()> {
    use crate::task_board::AgentTaskBoardService;
    use session_port::chat_stream::SchedulerLlmTiming;
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskDetailActivity as Activity, AgentSchedulerTaskDetailChange as Change,
        AgentSchedulerTaskRemainingAdjustment as Adjustment, AgentSchedulerTaskWorkLogChange as LogChange,
    };

    for_each_task_store_provider(|store, context| {
        let task = TaskId::new("agent-work-log-task")?;
        let run_id = RunId::new("agent-work-log-run")?;
        let start = TimestampMs(1_700_000_000_000);
        let end = TimestampMs(start.0 + 120_000);
        let mut initial = finite_task(task.as_str())?;
        initial.status = AgentTaskStatus::Assigned;
        store.create_task(context, initial)?;
        store.claim_task_run(context, ClaimTaskRunRequest {
            run_id: run_id.clone(),
            task_id: task.clone(),
            lease_acquired_at_ms: start,
            lease_expires_at_ms: Some(end),
        })?.expect("claim agent execution");

        let service = AgentTaskBoardService::new(store);
        let viewer = context.scope().project_scope().user_id().as_ref();
        // The source controls accounting even if an agent key matches a user ID.
        let timing = SchedulerLlmTiming { agent: viewer.into(), started_at_ms: start, elapsed_ms: 62_345 };
        let save = |change| service.change_task_detail(context, &task, viewer, change, None, end);
        save(Change::SetTimeTracking {
            expected_revision: 0,
            started_at_ms: None,
            ended_at_ms: None,
            estimate_minutes: Some(10),
            estimate_second_remainder: 0,
            remaining_minutes_override: None,
            remaining_second_remainder: 0,
        })?;
        save(Change::SaveWorkLog { log: LogChange {
            id: "human-work".into(), expected_revision: None, started_at_ms: start,
            spent_minutes: 1, spent_second_remainder: 5, description: String::new(),
            remaining: Adjustment::Auto,
        }})?;
        service.record_run_work_log(context, &task, &run_id, &timing, end)?;
        service.record_run_work_log(context, &task, &run_id, &timing, end)?;

        let tracking = service.task_detail(context, &task)?.unwrap().collaboration.time_tracking;
        assert_eq!(tracking.revision, 3);
        assert_eq!(tracking.spent_seconds(), 65);
        assert_eq!(tracking.remaining_seconds(), Some(535));
        let [_, ai] = tracking.work_logs.as_slice() else { panic!("expected one AI work log") };
        assert_eq!(ai.agent_run_id.as_deref(), Some(run_id.as_str()));
        assert_eq!(ai.author, viewer);
        assert_eq!(ai.started_at_ms, start);
        assert_eq!(ai.spent_seconds(), 63);
        assert!(!ai.can_manage);
        assert!(save(Change::DeleteWorkLog { id: ai.id.clone(), expected_revision: 1 }).is_err());
        let personal = store.list_work_logs(context, start, end, false)?;
        assert_eq!(personal.len(), 1);
        assert_eq!(personal[0].log.id, "human-work");
        let displayed = store.list_work_logs(context, start, end, true)?;
        assert_eq!(displayed.len(), 2);
        assert!(displayed.iter().any(|entry| entry.log.id == ai.id));
        let logs = store.list_task_logs(context, &task)?;
        assert_eq!(logs.iter().filter(|log| {
            log.run_id.as_ref() == Some(&run_id)
                && log.field_changes.as_ref().is_some_and(|field| {
                    matches!(&field.activity, Some(Activity::WorkLogAdded { work_log_id }) if *work_log_id == ai.id)
                })
        }).count(), 1);
        Ok(())
    })
}

#[test]
fn task_comments_link_scoped_files_and_preserve_them_on_retry() -> Result<()> {
    use crate::task_board::AgentTaskBoardService;
    use vw_api_agent_scheduler::{AgentSchedulerTaskAttachmentDto, AgentSchedulerTaskDetailChange};

    for_each_task_store_provider(|store, context| {
        let task = TaskId::new("task-with-comment-files")?;
        let other = TaskId::new("task-without-comment-files")?;
        for id in [&task, &other] {
            store.create_task(context, finite_task(id.as_str())?)?;
        }
        let file = AgentSchedulerTaskAttachmentDto {
            id: "comment-file".into(),
            name: "file.txt".into(),
            size_bytes: 1,
        };
        assert!(store.write_task_attachment(context, &task, &file, b"x", TimestampMs(10))?);

        let change = |id: &str, reply_to: Option<&str>| AgentSchedulerTaskDetailChange::Comment {
            id: id.to_owned(),
            reply_to: reply_to.map(str::to_owned),
            body: String::new(),
            attachments: Vec::new(),
            file_ids: vec![file.id.clone()],
            delivery: None,
        };
        let service = AgentTaskBoardService::new(store);
        let save = |task: &TaskId, change| {
            service.change_task_detail(context, task, "member", change, None, TimestampMs(11))
        };

        assert!(save(&other, change("invalid", None)).is_err());
        assert!(save(&task, change("comment", None))?.unwrap().1);
        assert!(save(&task, change("reply", Some("comment")))?.unwrap().1);
        let (detail, inserted) = save(&task, change("reply", Some("comment")))?.unwrap();
        assert!(!inserted);
        assert_eq!(detail.attachments, vec![file.clone()]);
        assert_eq!(detail.collaboration.comments.len(), 2);
        for comment in &detail.collaboration.comments {
            assert_eq!(comment.file_ids, vec![file.id.clone()]);
        }

        let delete = || AgentSchedulerTaskDetailChange::DeleteAttachment { id: file.id.clone() };
        save(&other, delete())?;
        assert_eq!(store.read_task_attachment(context, &task, &file.id)?, Some(b"x".to_vec()));
        let (detail, _) = save(&task, delete())?.unwrap();
        assert!(detail.attachments.is_empty());
        assert!(detail.collaboration.comments.iter().all(|comment| comment.file_ids.is_empty()));
        assert!(store.read_task_attachment(context, &task, &file.id)?.is_none());
        assert!(save(&task, delete())?.is_some());
        Ok(())
    })
}

#[test]
fn subtask_batch_edit_rejects_a_child_that_has_moved_to_another_parent() -> Result<()> {
    use crate::task_board::AgentTaskBoardService;
    use vw_api_agent_scheduler::{
        AgentSchedulerSubtaskChange, AgentSchedulerTaskDetailChange, AgentSchedulerTaskResolution,
        TASK_RESOLUTION_METADATA_KEY,
    };

    for_each_task_store_provider(|store, context| {
        let parent = TaskId::new("batch-parent")?;
        let next_parent = TaskId::new("batch-next-parent")?;
        let child = TaskId::new("batch-child")?;
        for id in [&parent, &next_parent, &child] {
            store.create_task(context, finite_task(id.as_str())?)?;
        }
        let service = AgentTaskBoardService::new(store);
        let set_parent = |parent: &TaskId| {
            service.change_task_detail(
                context,
                &child,
                "member",
                AgentSchedulerTaskDetailChange::SetParent {
                    parent_task_id: Some(parent.as_str().to_owned()),
                },
                None,
                TimestampMs(100),
            )
        };
        set_parent(&parent)?;
        service.change_subtask(
            context, &parent, &child,
            AgentSchedulerSubtaskChange::Priority { priority: 250 },
            TimestampMs(101),
        )?;
        set_parent(&next_parent)?;
        assert!(service.change_subtask(
            context, &parent, &child,
            AgentSchedulerSubtaskChange::Priority { priority: 750 },
            TimestampMs(102),
        ).is_err());

        let detail = service.task_detail(context, &child)?.expect("child exists");
        assert_eq!(detail.priority, Some(250));
        assert_eq!(detail.parent_task_id.as_deref(), Some(next_parent.as_str()));

        let archived = service
            .archive_task_checked(context, &child, None, TimestampMs(103), Some(&next_parent))?
            .expect("child archives");
        assert!(service
            .restore_task_checked(context, &child, None, TimestampMs(104), true, Some(&parent))
            .is_err());
        for resolved in [true, false] {
            service.change_subtask(
                context, &next_parent, &child,
                AgentSchedulerSubtaskChange::Resolved { resolved },
                TimestampMs(105),
            )?;
        }
        let change = AgentSchedulerSubtaskChange::Resolution {
            resolution: AgentSchedulerTaskResolution::NeedsDiscussion,
        };
        assert!(service.change_subtask(
            context, &parent, &child, change.clone(), TimestampMs(106),
        ).is_err());
        service.change_subtask(context, &next_parent, &child, change, TimestampMs(106))?;
        let restored = service
            .restore_task_checked(context, &child, None, TimestampMs(107), true, Some(&next_parent))?
            .expect("child restores");
        assert_eq!(restored.task.status, archived.task.status);
        assert!(restored.task.metadata.get("task_board.archived").is_none());
        assert_eq!(restored.task.metadata[vw_api_agent_scheduler::TASK_RESOLVED_METADATA_KEY], false);
        assert_eq!(restored.task.metadata[TASK_RESOLUTION_METADATA_KEY], "needs_discussion");
        Ok(())
    })
}

fn scheduler_store_fixture(
    database: GlobalDatabase,
    project_path: &Path,
) -> Result<(AgentSchedulerStore, AgentSchedulerContext)> {
    let tenant = TenantScope::default();
    ProjectStore::new(database.clone())?.create(
        &tenant,
        &ProjectInfo {
            id: "task-store-project".to_owned(),
            worktree: project_path.to_string_lossy().into_owned(),
            vcs: None,
            name: Some("Task store project".to_owned()),
            icon: None,
            commands: None,
            time: ProjectTimeInfo { created: 0, updated: 0, initialized: None },
            sandboxes: Vec::new(),
        },
    )?;
    let context = scheduler_context(
        project_path,
        tenant.platform_id().as_ref(),
        tenant.company_id().as_ref(),
        "task-store-project",
    )?;
    Ok((AgentSchedulerStore::from_database(database), context))
}

#[test]
fn workflow_handoff_edit_applies_on_entry_without_dispatching_existing_tasks() -> Result<()> {
    use vw_api_agent_scheduler::AgentSchedulerMoveTaskPayloadDto;
    use vw_api_task::TaskPoolWorkflowStepHandoffDto;

    for_each_task_store_provider(|store, context| {
        let original = crate::lifecycle_bridge::builtin_task_workflow_snapshot();
        let mut workflow = original.clone();
        let pending = workflow.steps.iter_mut().find(|step| step.status_key == "pending").unwrap();
        pending.handoff = TaskPoolWorkflowStepHandoffDto::Agent {
            agent_id: "main".into(),
            instructions: "Check the task".into(),
            completion_status_key: Some("running".into()),
            return_status_key: None,
            execution: None,
        };

        let mut current = finite_task("pending-current")?;
        current.status = AgentTaskStatus::Draft;
        current.metadata = json!({"task_board.status_key": "pending", "assignee": "current-owner"});
        let current = store.create_task(context, current)?;
        let mut legacy = finite_task("pending-legacy")?;
        legacy.status = AgentTaskStatus::Queued;
        legacy.metadata = json!({"assignee": "legacy-owner"});
        let legacy = store.create_task(context, legacy)?;
        let mut unrelated = finite_task("unrelated-running")?;
        unrelated.status = AgentTaskStatus::Running;
        unrelated.metadata = json!({"task_board.status_key": "running"});
        store.create_task(context, unrelated)?;

        assert!(store.replace_task_board_workflow_handoff(context, None, &workflow)?.is_none());
        assert_eq!(store.load_task_board_workflow(context)?, Some(workflow.clone()));

        let current_after = store.load_task(context, &current.id)?.unwrap();
        assert_eq!(current_after.metadata, current.metadata);
        assert_eq!(current_after.status, AgentTaskStatus::Draft);
        let legacy_after = store.load_task(context, &legacy.id)?.unwrap();
        assert_eq!(legacy_after.status, AgentTaskStatus::Draft);
        assert_eq!(legacy_after.metadata["task_board.status_key"], "pending");
        assert_eq!(legacy_after.metadata["assignee"], "legacy-owner");
        assert_eq!(legacy_after.assigned_to, legacy.assigned_to);
        assert_eq!(legacy_after.updated_at_ms, legacy.updated_at_ms);
        assert!(crate::engine::dispatch::ready_queued_finite_task(store, context, None)?.is_none());

        let service = crate::task_board::AgentTaskBoardService::new(store);
        let move_to = |from: &str, to: &str, timestamp| {
            service.move_task(context, &legacy.id, AgentSchedulerMoveTaskPayloadDto {
                from_status_key: Some(from.into()),
                to_status_key: to.into(),
                to_status: None,
                order_no: None,
            }, None, TimestampMs(timestamp))
        };
        move_to("pending", "pool", 10)?.unwrap();
        move_to("pool", "pending", 11)?.unwrap();
        let reentered = store.load_task(context, &legacy.id)?.unwrap();
        assert_eq!(reentered.status, AgentTaskStatus::Queued);
        assert_eq!(reentered.metadata["assignee"], "main");
        assert_eq!(reentered.metadata["task_board.step_instructions"], "Check the task");
        assert!(store
            .replace_task_board_workflow_handoff(context, Some(&workflow), &original)?
            .is_some_and(|conflict| conflict.contains("pending")));
        assert_eq!(store.load_task_board_workflow(context)?, Some(workflow));
        Ok(())
    })
}

#[test]
fn workflow_handoff_same_step_and_stale_run_match_across_storage_backends() -> Result<()> {
    for_each_task_store_provider(|store, context| {
        store.save_task_board_workflow(context, &crate::lifecycle_bridge_tests::workflow())?;
        let id = TaskId::new("provider-handoff")?;
        let mut task = finite_task(id.as_str())?;
        task.status = AgentTaskStatus::Draft;
        task.metadata = json!({"task_board.status_key":"human"});
        store.create_task(context, task)?;
        let service = crate::task_board::AgentTaskBoardService::new(store);
        let payload = || vw_api_agent_scheduler::AgentSchedulerMoveTaskPayloadDto {
            from_status_key: Some("human".into()), to_status_key: "agent".into(), to_status: None, order_no: None };
        service.move_task(context, &id, payload(), None, TimestampMs(10))?.unwrap();
        service.move_task(context, &id, payload(), None, TimestampMs(11))?.unwrap();
        let run_id = RunId::new("provider-run")?;
        let claim = || super::store::runs::ClaimReadyTaskRunRequest { run_id: run_id.clone(), task_id: id.clone(),
            lease_acquired_at_ms: TimestampMs(20), lease_expires_at_ms: Some(TimestampMs(200)) };
        assert!(store.claim_ready_task_run(context, claim())?.is_some());
        assert!(store.claim_ready_task_run(context, claim())?.is_none());
        service.move_task(context, &id, vw_api_agent_scheduler::AgentSchedulerMoveTaskPayloadDto {
            from_status_key: Some("agent".into()), to_status_key: "human".into(), to_status: None, order_no: None }, None, TimestampMs(21))?.unwrap();
        assert!(!store.update_task_for_run(context, &id, &run_id, Some(AgentTaskStatus::Completed), Default::default(), TimestampMs(22))?);
        let task = store.load_task(context, &id)?.unwrap();
        assert_eq!(task.metadata["task_board.status_key"], "human");
        assert_eq!(task.metadata["task_board.entry_revision"], 2);
        assert_eq!(task.status, AgentTaskStatus::Draft);
        assert_eq!(store.load_latest_run_for_task(context, &id)?.unwrap().attempt, 1);
        Ok(())
    })
}

#[test]
fn task_board_creation_keeps_properties_and_hierarchy_atomic_on_both_backends() -> Result<()> {
    use vw_api_agent_scheduler::{
        AgentSchedulerMoveTaskPayloadDto, AgentSchedulerTaskBoardCreateDetailsDto,
        AgentSchedulerTaskChangeField as Field, AgentSchedulerTaskDetailActivity as Activity,
        AgentSchedulerTaskDetailChange as Change, AgentSchedulerTaskPropertyDto, AgentSchedulerTaskPropertyKind,
        AgentSchedulerTaskPropertyValue, TASK_PROPERTY_VALUES_METADATA_KEY,
    };

    for_each_task_store_provider(|store, context| {
        let top = store.create_task(context, finite_task("top")?)?;
        let child = store.create_task(context, finite_task("child")?)?;
        store.edit_task_properties(context, |properties| {
            properties.push(AgentSchedulerTaskPropertyDto {
                id: "verified".into(),
                name: "Verified".into(),
                kind: AgentSchedulerTaskPropertyKind::Checkbox,
                icon: Default::default(),
                description: String::new(),
                options: Vec::new(),
                archived: false,
            });
            Ok(())
        })?;
        let (middle, created) = store.create_task_with_board_details(
            context,
            finite_task("middle")?,
            Some(AgentSchedulerTaskBoardCreateDetailsDto {
                resolution: Some(vw_api_agent_scheduler::AgentSchedulerTaskResolution::PendingObservation),
                start_date: Some("2026-12-02".into()),
                due_date: Some("2026-12-03".into()),
                parent_task_id: Some("top".into()),
                source_comment_id: None,
                subtask_phase: None,
                child_task_ids: vec!["child".into()],
                properties: [("verified".into(), Some(AgentSchedulerTaskPropertyValue::Checkbox(true)))].into(),
                ..Default::default()
            }),
        )?;
        assert!(created);
        assert_eq!(
            middle.metadata[vw_api_agent_scheduler::TASK_RESOLUTION_METADATA_KEY],
            "pending_observation"
        );
        assert_eq!(
            middle.metadata[TASK_PROPERTY_VALUES_METADATA_KEY]["verified"]["value"],
            json!(true)
        );
        let service = crate::task_board::AgentTaskBoardService::new(store);
        let detail = service.task_detail(context, &middle.id)?.expect("middle task");
        assert_eq!(detail.collaboration.start_date.as_deref(), Some("2026-12-02"));
        assert_eq!(detail.collaboration.due_date.as_deref(), Some("2026-12-03"));
        assert_eq!(detail.parent_task_id.as_deref(), Some("top"));
        assert_eq!(detail.child_task_ids, vec!["child".to_string()]);

        let rejected = TaskId::new("cycle")?;
        assert!(store.create_task_with_board_details(
            context,
            finite_task(rejected.as_str())?,
            Some(AgentSchedulerTaskBoardCreateDetailsDto {
                parent_task_id: Some("child".into()),
                child_task_ids: vec!["top".into()],
                ..Default::default()
            }),
        ).is_err());
        assert!(store.load_task(context, &rejected)?.is_none());
        assert_eq!(store.list_child_task_ids(context, &top.id)?, vec!["middle".to_string()]);

        let (_, created) = store.create_task_with_board_details(
            context,
            finite_task("top")?,
            Some(AgentSchedulerTaskBoardCreateDetailsDto {
                child_task_ids: vec!["child".into()],
                ..Default::default()
            }),
        )?;
        assert!(!created);
        assert_eq!(
            service.task_detail(context, &child.id)?.expect("child task").parent_task_id.as_deref(),
            Some("middle")
        );

        for (parent, subtask) in [(&top.id, &middle.id), (&middle.id, &child.id)] {
            let logs = store.list_task_logs(context, parent)?;
            assert_eq!(logs.len(), 1);
            assert_eq!(
                logs[0].field_changes.as_ref().unwrap().activity,
                Some(Activity::SubtaskAdded { task_id: subtask.as_str().into() }),
            );
        }

        for now in [20, 21] {
            service.change_task_detail(
                context, &child.id, "member",
                Change::SetParent { parent_task_id: Some(top.id.as_str().into()) },
                None, TimestampMs(now),
            )?;
        }
        let child_id = child.id.as_str().to_owned();
        for (parent, activity) in [
            (&middle.id, Activity::SubtaskRemoved { task_id: child_id.clone() }),
            (&top.id, Activity::SubtaskAdded { task_id: child_id }),
        ] {
            let logs = store.list_task_logs(context, parent)?;
            assert_eq!(logs.len(), 2);
            assert_eq!(logs[1].field_changes.as_ref().unwrap().activity, Some(activity));
        }
        service.change_task_detail(
            context, &child.id, "member", Change::SetPriority { priority: 7 }, None, TimestampMs(22),
        )?;
        service.move_task(
            context, &child.id,
            AgentSchedulerMoveTaskPayloadDto {
                from_status_key: None,
                to_status_key: "backlog".into(),
                to_status: None,
                order_no: None,
            },
            None, TimestampMs(23),
        )?;
        service.archive_task(context, &child.id, None, TimestampMs(24))?;
        service.restore_task(context, &child.id, None, TimestampMs(25))?;
        service.soft_delete_task(context, &child.id, None, TimestampMs(26))?;
        let child_id = || child.id.as_str().to_owned();
        let logs = store.list_task_logs(context, &top.id)?;
        let details = logs[2..].iter().map(|log| log.field_changes.as_ref().unwrap()).collect::<Vec<_>>();
        assert_eq!(details[0].changes[0].field, Field::Priority);
        assert_eq!(details.iter().filter_map(|entry| entry.activity.clone()).collect::<Vec<_>>(), vec![
            Activity::SubtaskUpdated { task_id: child_id() },
            Activity::SubtaskStatusChanged { task_id: child_id() },
            Activity::SubtaskArchived { task_id: child_id() },
            Activity::SubtaskRestored { task_id: child_id() },
            Activity::SubtaskDeleted { task_id: child_id() },
        ]);
        Ok(())
    })
}

#[test]
fn task_duplicate_relation_round_trips_and_rejects_cycles() -> Result<()> {
    use vw_api_agent_scheduler::AgentSchedulerTaskDetailChange::SetDuplicateOf;

    for_each_task_store_provider(|store, context| {
        let source = store.create_task(context, finite_task("duplicate")?)?;
        let original = store.create_task(context, finite_task("original")?)?;
        let service = crate::task_board::AgentTaskBoardService::new(store);
        let set_original = |id: &TaskId, original_task_id: Option<String>| {
            service.change_task_detail(
                context,
                id,
                "tester",
                SetDuplicateOf { original_task_id },
                None,
                TimestampMs(10),
            )
        };
        set_original(&source.id, Some(original.id.as_str().to_owned()))?;
        assert_eq!(
            service.task_detail(context, &source.id)?.unwrap().duplicate_of_task_id.as_deref(),
            Some(original.id.as_str())
        );
        assert_eq!(store.load_task(context, &source.id)?.unwrap().status, source.status);
        assert!(set_original(&original.id, Some(source.id.as_str().to_owned())).is_err());
        assert!(set_original(&original.id, Some("missing".into())).is_err());
        assert!(
            service.task_detail(context, &original.id)?.unwrap().duplicate_of_task_id.is_none()
        );

        set_original(&source.id, None)?;
        assert!(service.task_detail(context, &source.id)?.unwrap().duplicate_of_task_id.is_none());
        Ok(())
    })
}

#[test]
fn task_followers_preserve_existing_members_and_distinguish_an_empty_list() -> Result<()> {
    use vw_api_agent_scheduler::AgentSchedulerTaskDetailChange::SetFollower;

    for_each_task_store_provider(|store, context| {
        let task = store.create_task(context, finite_task("followers")?)?;
        let service = crate::task_board::AgentTaskBoardService::new(store);
        let viewer = context.scope().project_scope().user_id().as_ref();
        let set = |member_id: &str, following, keep_viewer_following| {
            service.change_task_detail(
                context,
                &task.id,
                viewer,
                SetFollower { member_id: member_id.to_owned(), following, keep_viewer_following },
                None,
                TimestampMs(10),
            )
        };
        let followers = || -> Result<_> {
            Ok(service.task_detail(context, &task.id)?.expect("task detail").collaboration.follower_ids)
        };

        assert_eq!(followers()?, None);
        set("colleague", true, true)?;
        set("colleague", true, false)?;
        assert_eq!(followers()?, Some(vec![viewer.to_owned(), "colleague".to_owned()]));

        set(viewer, false, false)?;
        set("colleague", false, true)?;
        assert_eq!(followers()?, Some(Vec::new()));
        Ok(())
    })
}

#[test]
fn task_reactions_are_idempotent_and_scoped_to_the_actor() -> Result<()> {
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskDetailActivity as Activity, AgentSchedulerTaskDetailChange::SetReaction,
        AgentSchedulerTaskReactionDto,
    };

    for_each_task_store_provider(|store, context| {
        let task = store.create_task(context, finite_task("reactions")?)?;
        let service = crate::task_board::AgentTaskBoardService::new(store);
        let viewer = context.scope().project_scope().user_id().as_ref();
        let set = |author: &str, emoji: &str, reacted| {
            service.change_task_detail(
                context,
                &task.id,
                author,
                SetReaction { emoji: emoji.to_owned(), reacted },
                None,
                TimestampMs(10),
            )
        };
        set(viewer, "👍", true)?;
        set(viewer, "👍", true)?;
        set("another-reactor", "👍", true)?;
        let reactions = || -> Result<_> {
            Ok(service.task_detail(context, &task.id)?.expect("task detail").reactions)
        };
        assert_eq!(
            reactions()?,
            vec![AgentSchedulerTaskReactionDto { emoji: "👍".into(), count: 2, reacted: true }]
        );
        assert!(set(viewer, "plain text", true).is_err());
        set(viewer, "👍", false)?;
        set(viewer, "👍", false)?;
        assert_eq!(
            reactions()?,
            vec![AgentSchedulerTaskReactionDto { emoji: "👍".into(), count: 1, reacted: false }]
        );
        set("another-reactor", "👍", false)?;
        assert!(reactions()?.is_empty());
        let activities = store.list_task_logs(context, &task.id)?.into_iter()
            .map(|log| log.field_changes.unwrap())
            .map(|entry| (entry.author, entry.activity))
            .collect::<Vec<_>>();
        let reaction = |added| Some(Activity::ReactionChanged { emoji: "👍".into(), comment: false, added });
        assert_eq!(activities, vec![
            (viewer.into(), reaction(true)),
            ("another-reactor".into(), reaction(true)),
            (viewer.into(), reaction(false)),
            ("another-reactor".into(), reaction(false)),
        ]);
        Ok(())
    })
}

#[test]
fn comment_reactions_and_resolution_persist_on_their_own_thread() -> Result<()> {
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskDetailActivity as Activity, AgentSchedulerTaskDetailChange as Change,
        AgentSchedulerTaskReactionDto,
    };

    for_each_task_store_provider(|store, context| {
        let task = store.create_task(context, finite_task("task-comment-resolve")?)?;
        let service = crate::task_board::AgentTaskBoardService::new(store);
        let viewer = context.scope().project_scope().user_id().as_ref();
        let save = |author, change, now| {
            service.change_task_detail(context, &task.id, author, change, None, TimestampMs(now))
        };
        let comment = |id: &str, reply_to: Option<&str>| Change::Comment {
            id: id.to_owned(),
            reply_to: reply_to.map(str::to_owned),
            body: id.to_owned(),
            attachments: Vec::new(),
            file_ids: Vec::new(),
            delivery: None,
        };
        let react = |id: &str, reacted| Change::SetCommentReaction {
            id: id.to_owned(),
            emoji: "👍".into(),
            reacted,
        };
        let resolve = |id: &str, resolved| Change::SetThreadResolved { id: id.to_owned(), resolved };
        save(viewer, comment("root", None), 10)?;
        save(viewer, comment("reply", Some("root")), 11)?;
        save(viewer, comment("other", None), 12)?;

        save(viewer, react("reply", true), 13)?;
        save(viewer, react("reply", true), 14)?;
        save("another-reactor", react("reply", true), 15)?;
        assert!(save(viewer, react("missing", true), 16).is_err());
        assert!(save(viewer, resolve("reply", true), 17).is_err());
        save(viewer, resolve("root", true), 18)?;
        save(viewer, resolve("root", true), 19)?;
        assert!(!save(viewer, comment("reply", Some("root")), 20)?.unwrap().1);
        assert!(save(viewer, comment("late", Some("root")), 21).is_err());

        let detail = service.task_detail(context, &task.id)?.expect("task detail");
        let [root, reply, other] = detail.collaboration.comments.as_slice() else {
            panic!("expected two root comments and a reply");
        };
        assert_eq!(root.resolved_at_ms, Some(TimestampMs(18)));
        assert!(root.reactions.is_empty());
        assert!(other.resolved_at_ms.is_none());
        assert!(detail.reactions.is_empty());
        assert_eq!(
            reply.reactions,
            vec![AgentSchedulerTaskReactionDto { emoji: "👍".into(), count: 2, reacted: true }]
        );

        let (detail, _) = save(viewer, react("reply", false), 22)?.unwrap();
        assert_eq!(
            detail.collaboration.comments[1].reactions,
            vec![AgentSchedulerTaskReactionDto { emoji: "👍".into(), count: 1, reacted: false }]
        );
        save(viewer, resolve("root", false), 23)?;
        assert!(save(viewer, comment("late", Some("root")), 24)?.unwrap().1);
        let activities = store.list_task_logs(context, &task.id)?.into_iter()
            .filter_map(|log| log.field_changes.and_then(|details| details.activity))
            .filter(|entry| !matches!(entry, Activity::CommentPosted { .. }))
            .collect::<Vec<_>>();
        let reaction = |added| Activity::ReactionChanged { emoji: "👍".into(), comment: true, added };
        assert_eq!(activities, vec![
            reaction(true), reaction(true), Activity::ThreadResolved,
            reaction(false), Activity::ThreadReopened,
        ]);
        Ok(())
    })
}

#[test]
fn editing_and_deleting_comments_enforces_ownership_and_preserves_replies() -> Result<()> {
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskDetailActivity as Activity, AgentSchedulerTaskDetailChange as Change,
    };

    for_each_task_store_provider(|store, context| {
        let task = store.create_task(context, finite_task("edit-comments")?)?;
        let service = crate::task_board::AgentTaskBoardService::new(store);
        let viewer = context.scope().project_scope().user_id().as_ref();
        let save = |author, change| {
            service.change_task_detail(context, &task.id, author, change, None, TimestampMs(10))
        };
        let post = |id: &str, parent: Option<&str>| Change::Comment {
            id: id.into(),
            reply_to: parent.map(str::to_owned),
            body: id.into(),
            attachments: Vec::new(),
            file_ids: Vec::new(),
            delivery: None,
        };
        let edit = |expected: &str| Change::EditComment {
            id: "root".into(),
            expected_body: expected.into(),
            body: "updated".into(),
        };
        let delete = || Change::DeleteComment { id: "root".into() };

        save(viewer, post("root", None))?;
        let (detail, _) = save("other-member", post("reply", Some("root")))?.unwrap();
        assert!(detail.collaboration.comments[0].can_manage);
        assert!(!detail.collaboration.comments[1].can_manage);
        assert!(save("other-member", edit("root")).is_err());
        assert!(save("other-member", delete()).is_err());
        assert!(save(viewer, edit("stale")).is_err());

        let (detail, _) = save(viewer, edit("root"))?.unwrap();
        assert_eq!(detail.collaboration.comments[0].body, "updated");
        assert_eq!(detail.collaboration.comments[0].edited_at_ms, Some(TimestampMs(10)));
        save(viewer, edit("root"))?;

        let (detail, _) = save(viewer, delete())?.unwrap();
        let comments = &detail.collaboration.comments;
        assert!(comments[0].deleted);
        assert!(comments[0].author.is_empty());
        assert!(comments[0].body.is_empty());
        assert_eq!(comments[1].body, "reply");
        assert_eq!(comments[1].reply_to.as_deref(), Some("root"));
        assert!(save(viewer, post("root", None)).is_err());
        save(viewer, delete())?;
        let logs = store.list_task_logs(context, &task.id)?;
        assert_eq!(logs.len(), 4);
        let changes = logs.into_iter().map(|log| log.field_changes.unwrap()).collect::<Vec<_>>();
        assert!(changes.iter().all(|activity| activity.changes.is_empty()));
        assert_eq!(changes[1].author, "other-member");
        assert_eq!(changes.into_iter().filter_map(|entry| entry.activity).collect::<Vec<_>>(), vec![
            Activity::CommentPosted { comment_id: "root".into(), reply: false },
            Activity::CommentPosted { comment_id: "reply".into(), reply: true },
            Activity::CommentEdited,
            Activity::CommentDeleted,
        ]);
        Ok(())
    })
}

#[test]
fn task_reply_turn_options_snapshot_survives_reopen_and_is_private() -> Result<()> {
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskAgentTurnDto, AgentSchedulerTaskAgentTurnStatus as Status,
        AgentSchedulerTaskDetailActivity as Activity, AgentSchedulerTaskDetailChange as Change,
        AgentSchedulerTaskReplyDelivery, AgentSchedulerTaskReplyExecutionDto, AgentSchedulerTaskReplyMode,
        AgentSchedulerTaskReplyOptions,
    };
    use crate::task_board::detail::{
        PendingTaskReply, TaskReplyExecution, TaskReplyTrace, task_reply_executions,
    };
    use vw_api_chat_identity::SessionAgentIdentity;

    for_each_task_store_provider(|store, context| {
        let task = store.create_task(context, finite_task("task-reply-activity")?)?;
        let service = crate::task_board::AgentTaskBoardService::new(store);
        let author = context.scope().project_scope().user_id().as_ref();
        let agent = "acp-test";
        let comment_id = "comment-with-reply";
        let options = AgentSchedulerTaskReplyOptions {
            model: Some("test-connection/test/model".into()),
            tool_ids: Some(vec![]),
            skill_ids: Some(vec!["project-skill".into()]),
            mcp_tool_ids: Some(vec!["mcp_project_resource".into()]),
            ..Default::default()
        };
        let pending = TaskReplyExecution { backend: None, options: options.clone() };
        let change = Change::Comment {
                id: comment_id.into(),
                reply_to: None,
                body: "Private note".into(),
                attachments: Vec::new(),
                file_ids: Vec::new(),
                delivery: Some(AgentSchedulerTaskReplyDelivery {
                    agent: agent.into(),
                    mode: AgentSchedulerTaskReplyMode::Start,
                    active_turn_id: None,
                    execution: Some(options),
                }),
        };
        service.change_task_detail(
            context, &task.id, author, change.clone(),
            Some(PendingTaskReply {
                turn: AgentSchedulerTaskAgentTurnDto {
                    agent: agent.into(),
                    session_id: "test-session".into(),
                    status: Status::Queued,
                    agent_binding: None,
                    response: String::new(),
                    execution: None,
                },
                execution: pending.clone(),
            }),
            TimestampMs(10),
        )?;
        let replay = service.change_task_detail(
            context, &task.id, author, change, None, TimestampMs(11),
        )?.expect("task detail");
        assert!(!replay.1);
        let loaded = store.load_task(context, &task.id)?.expect("reloaded task");
        assert_eq!(task_reply_executions(&loaded)?.get(comment_id), Some(&pending));
        assert!(loaded.metadata.get("model").is_none());
        assert!(!serde_json::to_string(&replay.0)?.contains("test-connection"));
        assert!(!serde_json::to_string(&replay.0)?.contains("reply_executions"));

        let execution = AgentSchedulerTaskReplyExecutionDto {
            duration_ms: 62_500,
            started_at_ms: Some(TimestampMs(10_000)),
            model: Some("actual/model".into()),
            steps: Vec::new(),
        };
        let agent_binding = SessionAgentIdentity {
            agent: "acp-test".into(),
            label: Some("Test ACP".into()),
            acp_agent: Some("test".into()),
        };
        for (status, now, execution) in [
            (Status::Running, 10_000, None),
            (Status::Completed, 72_500, Some(execution.clone())),
            (Status::Completed, 72_501, Some(execution)),
        ] {
            let trace = execution.map(|execution| TaskReplyTrace {
                execution,
                agent_binding: Some(agent_binding.clone()),
            });
            service.update_reply_turn(
                context, &task.id, comment_id, status, "Private response".into(), trace, TimestampMs(now),
            )?;
        }
        let detail = service.task_detail(context, &task.id)?.expect("task detail");
        let [source, result] = detail.collaboration.comments.as_slice() else {
            panic!("the completed turn should publish exactly one result comment");
        };
        let turn = source.agent_turn.as_ref().unwrap();
        assert_eq!(turn.status, Status::Completed);
        assert!(turn.response.is_empty());
        assert_eq!(turn.execution.as_ref().unwrap().model.as_deref(), Some("actual/model"));
        assert_eq!(turn.agent_binding.as_ref(), Some(&agent_binding));
        assert_eq!(result.reply_to.as_deref(), Some(comment_id));
        let attribution = result.agent_comment.as_ref().expect("assistant attribution");
        assert_eq!(attribution.trigger_comment_id, comment_id);
        assert_eq!(attribution.agent, agent);
        assert_eq!(attribution.agent_binding.as_ref(), Some(&agent_binding));
        assert_eq!(result.body, "Private response");
        assert!(!result.can_manage);
        let work_logs = &detail.collaboration.time_tracking.work_logs;
        let [work_log] = work_logs.as_slice() else {
            panic!("a completed reply should record exactly one work log");
        };
        assert_eq!(work_log.reply_comment_id.as_deref(), Some(comment_id));
        assert_eq!(work_log.author, author);
        assert_eq!(work_log.started_at_ms, TimestampMs(10_000));
        assert_eq!(work_log.spent_seconds(), 63);
        let entries = store.list_work_logs(context, TimestampMs(10_000), TimestampMs(10_001), false)?;
        assert!(entries.iter().any(|entry| entry.task_id == task.id.as_str() && entry.log.id == work_log.id));
        let logs = store.list_task_logs(context, &task.id)?;
        assert_eq!(logs.len(), 3);
        for (log, status, now) in
            [(&logs[1], Status::Running, 10_000), (&logs[2], Status::Completed, 72_500)]
        {
            let entry = log.field_changes.as_ref().unwrap();
            assert_eq!(entry.author, agent);
            assert_eq!(entry.activity, Some(Activity::ReplyStatusChanged { status }));
            assert_eq!(log.timestamp_ms, TimestampMs(now));
            assert!(!serde_json::to_string(entry)?.contains("Private"));
        }
        Ok(())
    })
}

#[test]
fn creating_subtask_reads_comment_context_from_the_validated_parent() -> Result<()> {
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskBoardCreateDetailsDto, AgentSchedulerTaskDetailChange as Change,
    };

    for_each_task_store_provider(|store, context| {
        let mut parent = finite_task("comment-source-parent")?;
        parent.metadata = json!({"prompt": "parent requirements"});
        let parent = store.create_task(context, parent)?;
        let other = store.create_task(context, finite_task("comment-other-parent")?)?;
        let service = crate::task_board::AgentTaskBoardService::new(store);
        let viewer = context.scope().project_scope().user_id().as_ref();
        service.change_task_detail(
            context,
            &parent.id,
            viewer,
            Change::Comment {
                id: "source".into(),
                reply_to: None,
                body: "source findings".into(),
                attachments: Vec::new(),
                file_ids: Vec::new(),
                delivery: None,
            },
            None,
            TimestampMs(10),
        )?;

        let mut child = finite_task("child-from-comment")?;
        child.metadata = json!({"prompt": "follow up"});
        let details = |id: &TaskId| AgentSchedulerTaskBoardCreateDetailsDto {
            parent_task_id: Some(id.as_str().into()),
            source_comment_id: Some("source".into()),
            ..Default::default()
        };
        assert!(
            store
                .create_task_with_board_details(context, child.clone(), Some(details(&other.id)))
                .is_err()
        );
        assert!(store.load_task(context, &child.id)?.is_none());
        let (task, created) =
            store.create_task_with_board_details(context, child, Some(details(&parent.id)))?;
        assert!(created);
        let prompt = task.metadata["prompt"].as_str().expect("child prompt");
        assert!(prompt.starts_with("follow up"));
        assert!(prompt.contains("parent requirements"));
        assert!(prompt.contains("source findings"));
        assert_eq!(task.metadata["task_board.comment_source"]["comment_id"], "source");
        assert_eq!(
            store.list_child_task_ids(context, &parent.id)?,
            vec![task.id.as_str().to_owned()]
        );
        Ok(())
    })
}

#[test]
fn parentless_task_detail_omits_phase_and_rejects_phase_changes() -> Result<()> {
    use crate::task_board::AgentTaskBoardService;
    use crate::task_board::detail::{PARENT_TASK_KEY, SUBTASK_PHASE_KEY};
    use vw_api_agent_scheduler::AgentSchedulerTaskDetailChange;

    for_each_task_store_provider(|store, context| {
        let task = store.create_task(context, finite_task("phase-parentless")?)?;
        let now = TimestampMs(task.updated_at_ms.0 + 1);
        let service = AgentTaskBoardService::new(store);
        for parent in [None, Some(" \t")] {
            store
                .edit_task_board_task(context, &task.id, Default::default(), |current| {
                    let mut metadata = current.metadata.clone();
                    if let Some(parent) = parent {
                        metadata[PARENT_TASK_KEY] = json!(parent);
                    }
                    metadata[SUBTASK_PHASE_KEY] = json!(2);
                    Ok(AgentTaskBoardUpdate {
                        title: None,
                        status: None,
                        metadata,
                        updated_at_ms: now,
                    })
                })?
                .expect("task exists");
            let detail = service.task_detail(context, &task.id)?.expect("task detail exists");
            assert!(detail.parent_task_id.is_none());
            assert!(serde_json::to_value(detail)?.get("subtask_phase").is_none());
            for phase in [Some(1), None] {
                let error = service
                    .change_task_detail(
                        context,
                        &task.id,
                        "member",
                        AgentSchedulerTaskDetailChange::SetSubtaskPhase { phase },
                        None,
                        now,
                    )
                    .expect_err("parentless task has no phase to edit");
                assert_eq!(error.root_cause().to_string(), "only subtasks have phases");
            }
        }
        Ok(())
    })
}

#[test]
fn subtask_phases_gate_both_claim_paths_until_lower_runs_finish() -> Result<()> {
    use crate::engine::dispatch::{DispatchBlocker, DispatchReadinessSnapshot, ready_queued_finite_task};
    use crate::store::runs::{AgentRunFinishStatus, ClaimReadyTaskRunRequest};
    use crate::task_board::{AgentTaskBoardService, apply_workflow_status};
    use vw_api_agent_scheduler::{AgentSchedulerMoveTaskPayloadDto, AgentSchedulerTaskBoardCreateDetailsDto};

    for_each_task_store_provider(|store, context| {
        let workflow = crate::lifecycle_bridge_tests::workflow();
        store.save_task_board_workflow(context, &workflow)?;
        let parent = store.create_task(context, finite_task("phase-parent")?)?;
        let other_parent = store.create_task(context, finite_task("phase-other-parent")?)?;
        let child = |id: &str, parent: &TaskId, phase, status| -> Result<_> {
            let mut task = finite_task(id)?;
            apply_workflow_status(&workflow, "agent", task.metadata.as_object_mut().unwrap())?;
            task.status = status;
            let details = AgentSchedulerTaskBoardCreateDetailsDto {
                parent_task_id: Some(parent.as_str().to_owned()),
                subtask_phase: phase,
                ..Default::default()
            };
            Ok(store.create_task_with_board_details(context, task, Some(details))?.0)
        };
        let early = child("phase-early", &parent.id, Some(1), AgentTaskStatus::Assigned)?;
        let peer = child("phase-peer", &parent.id, Some(1), AgentTaskStatus::Assigned)?;
        let later = child("phase-later", &parent.id, Some(4), AgentTaskStatus::Queued)?;
        let last = child("phase-last", &parent.id, Some(5), AgentTaskStatus::Assigned)?;
        let independent = child("phase-independent", &other_parent.id, Some(5), AgentTaskStatus::Assigned)?;
        let unphased = child("phase-none", &parent.id, None, AgentTaskStatus::Assigned)?;
        let now = TimestampMs(1_783_000_100_100);
        let claim = |task: &TaskId| {
            store.claim_task_run(context, ClaimTaskRunRequest {
                run_id: RunId::new(format!("run-{}", task.as_str()))?,
                task_id: task.clone(),
                lease_acquired_at_ms: now,
                lease_expires_at_ms: None,
            })
        };
        let claim_later = || store.claim_ready_task_run(context, ClaimReadyTaskRunRequest {
            run_id: RunId::new("run-phase-later")?,
            task_id: later.id.clone(),
            lease_acquired_at_ms: now,
            lease_expires_at_ms: None,
        });
        let mark_done = |task: &TaskId| -> Result<()> {
            store.edit_task_board_task(context, task, Default::default(), |current| {
                Ok(AgentTaskBoardUpdate {
                    title: None,
                    status: Some(AgentTaskStatus::Completed),
                    metadata: current.metadata.clone(),
                    updated_at_ms: now,
                })
            })?.expect("phased task");
            Ok(())
        };
        let close_step = |task: &TaskId| -> Result<()> {
            AgentTaskBoardService::new(store)
                .move_task(
                    context,
                    task,
                    AgentSchedulerMoveTaskPayloadDto {
                        from_status_key: Some("agent".into()),
                        to_status_key: "done".into(),
                        to_status: None,
                        order_no: None,
                    },
                    None,
                    now,
                )?
                .expect("phased task");
            Ok(())
        };

        let early_run = claim(&early.id)?.expect("phase 1 can run");
        let peer_run = claim(&peer.id)?.expect("same phase can run in parallel");
        assert!(claim(&independent.id)?.is_some());
        assert!(claim(&unphased.id)?.is_some());
        assert!(claim(&last.id)?.is_none());
        assert!(claim_later()?.is_none());
        assert!(ready_queued_finite_task(store, context, Some(&later.id))?.is_none());
        assert_eq!(
            DispatchReadinessSnapshot::load(store, context)?.blocker_for(&later)?,
            Some(DispatchBlocker::SubtaskPhase {
                phase: 1,
                task_ids: vec![early.id.clone(), peer.id.clone()],
            })
        );

        mark_done(&early.id)?;
        mark_done(&peer.id)?;
        close_step(&early.id)?;
        assert!(claim_later()?.is_none(), "a lower-phase lease still holds the barrier");
        assert_eq!(
            DispatchReadinessSnapshot::load(store, context)?.blocker_for(&later)?,
            Some(DispatchBlocker::SubtaskPhase {
                phase: 1,
                task_ids: vec![early.id.clone(), peer.id.clone()],
            })
        );
        store.finish_run(context, &early_run.id, AgentRunFinishStatus::Succeeded, now, None)?;
        store.finish_run(context, &peer_run.id, AgentRunFinishStatus::Succeeded, now, None)?;
        assert!(claim_later()?.is_none(), "a successful run did not close the workflow step");
        assert!(claim(&last.id)?.is_none());
        assert!(ready_queued_finite_task(store, context, Some(&later.id))?.is_none());
        assert_eq!(
            DispatchReadinessSnapshot::load(store, context)?.blocker_for(&later)?,
            Some(DispatchBlocker::SubtaskPhase { phase: 1, task_ids: vec![peer.id.clone()] })
        );
        close_step(&peer.id)?;
        assert!(claim_later()?.is_some());
        assert!(claim(&last.id)?.is_none());
        Ok(())
    })
}

#[test]
fn task_creation_tree_is_atomic_and_replays_across_store_backends() -> Result<()> {
    use crate::store::tasks::{TaskTreeCreateConflict, TaskTreeCreateNode};
    use vw_api_agent_scheduler::AgentSchedulerTaskBoardCreateDetailsDto;

    for_each_task_store_provider(|store, context| {
        let request_id = uuid::Uuid::new_v4();
        let existing = store.create_task(context, finite_task("existing-parent")?)?;
        let nodes = |bad_child| -> Result<Vec<_>> {
            Ok(vec![
                TaskTreeCreateNode {
                    task: finite_task("root")?,
                    parent_index: None,
                    details: AgentSchedulerTaskBoardCreateDetailsDto {
                        parent_task_id: Some(existing.id.as_str().to_owned()),
                        ..Default::default()
                    },
                },
                TaskTreeCreateNode {
                    task: finite_task("child")?,
                    parent_index: Some(0),
                    details: AgentSchedulerTaskBoardCreateDetailsDto {
                        subtask_phase: Some(2),
                        ..Default::default()
                    },
                },
                TaskTreeCreateNode {
                    task: finite_task("grandchild")?,
                    parent_index: Some(1),
                    details: AgentSchedulerTaskBoardCreateDetailsDto {
                        subtask_phase: Some(if bad_child { 0 } else { 1 }),
                        ..Default::default()
                    },
                },
            ])
        };
        let all = || store.list_tasks(context, AgentTaskFilter::default());
        let before = all()?;
        let logs_before = store.list_task_logs(context, &existing.id)?;
        let events_before = store.list_events_after(context, None, 100)?.len();
        assert!(store.create_task_tree(context, request_id, b"invalid", nodes(true)?).is_err());
        assert_eq!(all()?, before);
        assert_eq!(store.list_task_logs(context, &existing.id)?, logs_before);
        assert_eq!(store.list_events_after(context, None, 100)?.len(), events_before);

        let (tasks, created) =
            store.create_task_tree(context, request_id, b"valid", nodes(false)?)?;
        assert!(created);
        for (task, parent, phase) in [
            (&tasks[0], &existing.id, None),
            (&tasks[1], &tasks[0].id, Some(2)),
            (&tasks[2], &tasks[1].id, Some(1)),
        ] {
            let task = store.load_task(context, &task.id)?.expect("persisted tree node");
            assert_eq!(task.metadata["task_board.parent_task_id"], parent.as_str());
            assert_eq!(task.metadata["task_board.subtask_phase"].as_u64(), phase);
        }
        assert_eq!(
            tasks.iter().map(|task| task.id.as_str()).collect::<Vec<_>>(),
            ["ISSUE-1", "ISSUE-2", "ISSUE-3"],
        );
        assert_eq!(store.list_task_logs(context, &existing.id)?.len(), logs_before.len() + 1);
        let (replay, created) =
            store.create_task_tree(context, request_id, b"valid", nodes(false)?)?;
        assert!(!created);
        assert_eq!(replay, tasks);
        let conflict =
            store.create_task_tree(context, request_id, b"different", nodes(false)?).unwrap_err();
        assert!(conflict.is::<TaskTreeCreateConflict>());
        assert_eq!(all()?.len(), 4);
        assert_eq!(store.list_events_after(context, None, 100)?.len(), events_before + 3);
        Ok(())
    })
}

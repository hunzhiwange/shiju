use super::*;
use agent_project as project;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::{
    Json,
    extract::{Extension, Path as AxumPath},
};
use gateway_types::ApiError;
use serde_json::json;
use std::sync::Arc;
use tower::ServiceExt;
use vw_api_agent_scheduler::{
    AgentSchedulerCreateTaskRequest, AgentSchedulerCreateTaskResponse,
    AgentSchedulerOutboxDrainRequest as AgentSchedulerProjectOutboxDrainRequest, AgentTaskDto,
    AgentTaskKindDto, AgentTaskStatusDto,
};
use vw_api_transport::common::TimestampMs;

#[tokio::test]
async fn agent_scheduler_routes_exclude_removed_remote_resources() {
    let app = router_with_gateway::<()>(Arc::new(MinimalGateway)).with_state(());
    for path in [
        "/agent-scheduler/projects/project-a/workers",
        "/agent-scheduler/projects/project-a/teams",
        "/agent-scheduler/projects/project-a/tasks/task-a/runs/run-a/worker-events",
    ] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).expect("request"))
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "unexpected route: {path}");
    }
}

#[tokio::test]
async fn scheduler_project_route_wrappers_resolve_context_before_gateway_calls() {
    let temp = tempfile::tempdir().expect("temp project root");
    let project_path = temp.path().join("project-route-wrappers");
    std::fs::create_dir_all(&project_path).expect("project dir");
    let project_id = scheduler_project_id(&project_path);
    let tenant = project::default_tenant_scope();
    let gateway: Arc<dyn AgentSchedulerGateway> = Arc::new(MinimalGateway);

    let created = agent_scheduler_project_create_task(
        AxumPath(project_id.clone()),
        Extension(tenant.clone()),
        Extension(Arc::clone(&gateway)),
        Json(create_task_request("task-project-wrapper")),
    )
    .await
    .expect("project scoped create")
    .0;
    assert_eq!(created.task_id, "task-project-wrapper");

    assert_eq!(
        agent_scheduler_project_drain_outbox(
            AxumPath(project_id),
            Extension(tenant),
            Extension(gateway),
            Json(AgentSchedulerProjectOutboxDrainRequest {
                now_ms: TimestampMs(70),
                limit: Some(1),
            }),
        )
        .await
        .expect_err("default drain should fail")
        .to_string(),
        "agent scheduler project outbox gateway is not configured"
    );
}

#[tokio::test]
async fn task_reply_turn_options_route_hides_restricted_project() {
    use vw_api_transport::{ProjectScope, UserId};

    let directory = tempfile::tempdir().expect("project directory");
    let project_id = scheduler_project_id(directory.path());
    let tenant = project::default_tenant_scope();
    let owner = tenant.clone().with_user_id(UserId::new("acl-owner").unwrap());
    let scope = ProjectScope::new(owner, project_id.as_str().into()).unwrap();
    let store = project::runtime_store().unwrap();
    let access = store.project_access(&scope).unwrap().unwrap();
    let request = serde_json::from_value(json!({
        "expected": access,
        "visibility": "members",
        "members": ["acl-member"],
    }))
    .unwrap();
    assert!(matches!(
        store.update_project_access(&scope, request).unwrap(),
        project::store::AccessUpdate::Saved(_)
    ));

    let router = router_with_gateway::<()>(Arc::new(MinimalGateway));
    let outsider = router.clone().layer(Extension(tenant.clone()));
    for path in [
        format!("/agent-scheduler/projects/{project_id}/tasks/task-a/detail"),
        format!("/agent-scheduler/projects/{project_id}/tasks/task-a/reply-target"),
        format!("/agent-scheduler/projects/{project_id}/tasks/task-a/attachments/attachment-a"),
    ] {
        let response = outsider
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    let member = tenant.with_user_id(UserId::new("acl-member").unwrap());
    for (app, visible) in [(outsider, false), (router.layer(Extension(member)), true)] {
        let response = app
            .oneshot(Request::builder().uri("/agent-scheduler/tasks").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let payload = axum::body::to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let projects: serde_json::Value = serde_json::from_slice(&payload).unwrap();
        assert_eq!(
            projects.as_array().unwrap().iter().any(|item| item["project_id"] == project_id),
            visible
        );
    }
}

#[derive(Default)]
struct MinimalGateway;

#[async_trait::async_trait]
impl AgentSchedulerGateway for MinimalGateway {
    async fn reply_target(
        &self,
        context: task_scheduler_core::domain::AgentSchedulerContext,
        task_id: String,
        agent: Option<String>,
    ) -> Result<vw_api_agent_scheduler::AgentSchedulerTaskReplyTarget, ApiError> {
        assert!(context.project_path().is_dir());
        assert_eq!(task_id, "task-a");
        assert_eq!(agent.as_deref(), Some("profile:main"));
        Ok(vw_api_agent_scheduler::AgentSchedulerTaskReplyTarget {
            agent,
            session: vw_api_agent_scheduler::AgentSchedulerTaskReplySession::Idle,
            active_turn_id: None,
        })
    }

    async fn create_task(
        &self,
        request: AgentSchedulerCreateTaskRequest,
    ) -> Result<AgentSchedulerCreateTaskResponse, ApiError> {
        let task = AgentTaskDto {
            acp_native_selection: request.acp_native_selection,
            id: request.task_id,
            title: request.title,
            kind: request.kind,
            status: request.status.unwrap_or(AgentTaskStatusDto::Queued),
            assigned_to: request.assigned_to,
            team_id: request.team_id,
            room_id: request.room_id,
            project_room_id: request.project_room_id,
            delegated_to_team: request.delegated_to_team,
            schedule: request.schedule,
            timezone: request.timezone,
            next_scheduled_at: request.next_scheduled_at,
            last_executed_at: request.last_executed_at,
            dag: Vec::new(),
            created_at_ms: request.created_at_ms,
            updated_at_ms: request.created_at_ms,
            metadata: request.metadata,
        };
        Ok(AgentSchedulerCreateTaskResponse { task_id: task.id.clone(), task })
    }

    async fn list_tasks(
        &self,
        _query: AgentSchedulerTasksQuery,
    ) -> Result<AgentSchedulerTasksResponse, ApiError> {
        Ok(AgentSchedulerTasksResponse { tasks: Vec::new() })
    }

    async fn list_events(
        &self,
        _query: AgentSchedulerEventsQuery,
    ) -> Result<AgentSchedulerEventsResponse, ApiError> {
        Ok(AgentSchedulerEventsResponse { cursor: 0, events: Vec::new() })
    }

    async fn drain_outbox(
        &self,
        _request: AgentSchedulerOutboxDrainRequest,
    ) -> Result<AgentSchedulerOutboxDrainResponse, ApiError> {
        Ok(AgentSchedulerOutboxDrainResponse { claimed: 0, messages: Vec::new() })
    }
}

fn create_task_request(task_id: &str) -> AgentSchedulerCreateTaskRequest {
    AgentSchedulerCreateTaskRequest {
        acp_native_selection: None,
        task_id: task_id.to_string(),
        generate_task_id: false,
        title: "Create through gateway".to_string(),
        kind: AgentTaskKindDto::Finite,
        status: Some(AgentTaskStatusDto::Queued),
        spec_uri: "spec.md".to_string(),
        meta_uri: "meta.json".to_string(),
        assigned_to: None,
        team_id: None,
        room_id: None,
        project_room_id: None,
        delegated_to_team: None,
        schedule: None,
        timezone: None,
        next_scheduled_at: None,
        last_executed_at: None,
        metadata: json!({}),
        created_at_ms: TimestampMs(40),
    }
}

pub(super) fn scheduler_project_id(project_path: &std::path::Path) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    project_path.hash(&mut hasher);
    let project_id = format!("test-project-{:016x}", hasher.finish());
    project::store_local_test_project(&project::Info {
        id: project_id.clone(),
        worktree: project_path.to_string_lossy().into_owned(),
        vcs: None,
        name: Some("Agent Scheduler test project".to_owned()),
        icon: None,
        commands: None,
        time: project::TimeInfo { created: 0, updated: 0, initialized: None },
        sandboxes: Vec::new(),
    })
    .expect("register scheduler test project");
    project_id
}

#[tokio::test]
async fn task_reply_turn_options_route_resolves_project_before_dispatch() {
    let directory = tempfile::tempdir().unwrap();
    let project_id = scheduler_project_id(directory.path());
    let app = router_with_gateway::<()>(Arc::new(MinimalGateway))
        .layer(Extension(project::default_tenant_scope()));
    let response = app.oneshot(Request::builder()
        .uri(format!("/agent-scheduler/projects/{project_id}/tasks/task-a/reply-target?agent=profile%3Amain"))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
        json!({
            "agent": "profile:main", "session": "idle",
        })
    );
}

#[test]
fn parse_rfc3339_utc_ms_handles_z_millis_and_offsets() {
    use crate::store_gateway::parse_rfc3339_utc_ms;

    assert_eq!(parse_rfc3339_utc_ms("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(parse_rfc3339_utc_ms("1970-01-01T00:00:01.250Z"), Some(1_250));
    assert_eq!(parse_rfc3339_utc_ms("1970-01-01T08:00:00+08:00"), Some(0));
    assert_eq!(parse_rfc3339_utc_ms("1970-01-01T00:00:00-01:00"), Some(3_600_000));
    assert_eq!(parse_rfc3339_utc_ms("not-a-timestamp"), None);
}

#[test]
fn automatic_dispatch_wait_backs_off_when_idle_and_sleeps_precisely_until_due() {
    use crate::store_gateway::compute_automatic_dispatch_wait;
    use std::sync::Mutex;
    use std::time::Duration;

    let hint = Mutex::new(None);
    assert_eq!(compute_automatic_dispatch_wait(&hint, 10_000, false), Duration::from_secs(60));
    assert_eq!(compute_automatic_dispatch_wait(&hint, 10_000, true), Duration::from_secs(5));

    *hint.lock().unwrap() = Some(17_500);
    assert_eq!(compute_automatic_dispatch_wait(&hint, 10_000, false), Duration::from_millis(7_500));

    // Past due clears the stale hint and returns idle cap.
    assert_eq!(compute_automatic_dispatch_wait(&hint, 20_000, false), Duration::from_secs(60));
    assert_eq!(*hint.lock().unwrap(), None);

    // Very near due timestamp clamps to 100ms minimum to prevent busy-spin.
    *hint.lock().unwrap() = Some(20_010);
    assert_eq!(compute_automatic_dispatch_wait(&hint, 20_000, false), Duration::from_millis(100));

    // Far future due timestamp caps at 60s.
    *hint.lock().unwrap() = Some(500_000);
    assert_eq!(compute_automatic_dispatch_wait(&hint, 20_000, false), Duration::from_secs(60));
}

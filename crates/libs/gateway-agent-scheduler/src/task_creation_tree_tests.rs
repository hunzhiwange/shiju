use super::StoreBackedAgentSchedulerGateway;
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use std::sync::Arc;
use task_scheduler::store::tasks::AgentTaskFilter;
use tower::ServiceExt;

#[tokio::test]
async fn task_creation_tree_route_replays_and_rejects_invalid_or_cross_project_confirmation() {
    let directory = tempfile::tempdir().unwrap();
    let project_id = crate::routes_tests::scheduler_project_id(directory.path());
    let other_directory = tempfile::tempdir().unwrap();
    let other_id = crate::routes_tests::scheduler_project_id(other_directory.path());
    let tenant = agent_project::default_tenant_scope();
    let context = crate::resolve_project_context(tenant.clone(), &project_id).await.unwrap();
    let gateway = Arc::new(StoreBackedAgentSchedulerGateway::default());
    let member_id = context.scope().project_scope().user_id().as_ref();
    let mut workflow = task_scheduler::lifecycle_bridge::builtin_task_workflow_snapshot();
    workflow.steps[0].handoff =
        vw_api_task::TaskPoolWorkflowStepHandoffDto::Member { member_id: member_id.to_owned() };
    gateway.store.save_task_board_workflow(&context, &workflow).unwrap();
    let app: Router = Router::new()
        .nest("/v1", crate::router_with_gateway(gateway.clone()).layer(axum::Extension(tenant)));
    let submit = |project: &str, payload: &Value| {
        app.clone().oneshot(
            Request::post(format!("/v1/agent-scheduler/projects/{project}/tasks/tree"))
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
    };
    let mut payload = json!({
        "project_id": project_id,
        "request_id": uuid::Uuid::new_v4().to_string(),
        "status_key": "completed",
        "assignee": "member",
        "details": {"due_date": "2026-12-31"},
        "draft": {"title": "Root", "description": "Description", "children": [
            {"title": "Child", "description": "Details", "subtask_phase": 2, "children": [
                {"title": "Grandchild", "description": "Details"}]}
        ]}
    });
    let response = submit(&other_id, &payload).await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let mut injected = payload.clone();
    injected["draft"]["children"][0]["tools"] = json!(["shell"]);
    assert_eq!(
        submit(&project_id, &injected).await.unwrap().status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut invalid = payload.clone();
    invalid["draft"]["children"][0]["subtask_phase"] = json!(0);
    assert_eq!(submit(&project_id, &invalid).await.unwrap().status(), StatusCode::BAD_REQUEST);
    let mut invalid_dates = payload.clone();
    invalid_dates["details"]["start_date"] = json!("2027-01-01");
    assert_eq!(
        submit(&project_id, &invalid_dates).await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
    let mut invalid_status = payload.clone();
    invalid_status["status_key"] = json!("missing");
    assert_eq!(
        submit(&project_id, &invalid_status).await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
    assert!(gateway.store.list_tasks(&context, AgentTaskFilter::default()).unwrap().is_empty());

    let parse = |response: axum::response::Response| async {
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 256 * 1024).await.unwrap();
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&bytes));
        serde_json::from_slice::<Value>(&bytes).unwrap()
    };
    let (first, concurrent) =
        tokio::join!(submit(&project_id, &payload), submit(&project_id, &payload));
    let created = parse(first.unwrap()).await;
    assert_eq!(parse(concurrent.unwrap()).await, created);
    let tasks = created["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 3);
    assert_eq!(created["root_task_id"], tasks[0]["id"]);
    assert_eq!(tasks[0]["metadata"]["assignee"], "member");
    assert_eq!(tasks[0]["metadata"]["task_board.status_key"], "completed");
    assert_eq!(tasks[1]["metadata"]["task_board.status_key"], "pool");
    assert_eq!(tasks[2]["metadata"]["task_board.status_key"], "pool");
    assert_eq!(tasks[1]["metadata"]["assignee"], member_id);
    assert_eq!(tasks[2]["metadata"]["assignee"], member_id);
    let root = task_scheduler::domain::TaskId::new(tasks[0]["id"].as_str().unwrap()).unwrap();
    let detail = task_scheduler::task_board::AgentTaskBoardService::new(&gateway.store)
        .task_detail(&context, &root)
        .unwrap()
        .unwrap();
    assert_eq!(detail.collaboration.due_date.as_deref(), Some("2026-12-31"));
    assert_eq!(tasks[1]["metadata"]["task_board.parent_task_id"], tasks[0]["id"]);
    assert_eq!(tasks[1]["metadata"]["task_board.subtask_phase"], 2);
    assert_eq!(tasks[2]["metadata"]["task_board.parent_task_id"], tasks[1]["id"]);
    assert_eq!(parse(submit(&project_id, &payload).await.unwrap()).await, created);
    payload["draft"]["title"] = json!("Changed root");
    assert_eq!(submit(&project_id, &payload).await.unwrap().status(), StatusCode::CONFLICT);
    assert_eq!(gateway.store.list_tasks(&context, AgentTaskFilter::default()).unwrap().len(), 3);
    assert_eq!(
        gateway
            .store
            .list_events_after(&context, None, 100)
            .unwrap()
            .into_iter()
            .filter(|event| event.kind == task_scheduler::events::AgentEventKind::TaskCreated)
            .count(),
        3
    );

    payload["request_id"] = json!(uuid::Uuid::new_v4().to_string());
    payload["details"]["parent_task_id"] = created["root_task_id"].clone();
    payload["draft"]["children"] = json!([]);
    let mut foreign_parent = payload.clone();
    foreign_parent["project_id"] = json!(other_id);
    assert_eq!(submit(&other_id, &foreign_parent).await.unwrap().status(), StatusCode::BAD_REQUEST);
    let single = parse(submit(&project_id, &payload).await.unwrap()).await;
    assert_eq!(single["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(
        single["tasks"][0]["metadata"]["task_board.parent_task_id"],
        created["root_task_id"]
    );
}

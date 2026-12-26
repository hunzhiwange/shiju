use std::sync::{Arc, Mutex};

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use serde_json::json;
use tower::ServiceExt;

use super::StoreBackedAgentSchedulerGateway;

use gateway_types::ApiError;
use task_scheduler::store::tasks::AgentTaskFilter;
use task_scheduler_core::domain::AgentSchedulerContext;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};
use vw_api_agent_scheduler::AgentSchedulerTaskCreationDraft;
use vw_api_chat::chat::GatewayChatStreamRequest;
use vw_api_transport::{ProjectScope, TenantScope, UserId};

use crate::{TaskCreationDraftAgent, TaskCreationDraftRuntime, routes_tests::scheduler_project_id};

const PLAN_SKILL: &str =
    include_str!("../../../../assets/create-task-plan-skills/create-task-plans/SKILL.md");
const SINGLE_TASK: &str = r#"{"title":" Test permissions ","description":" Add coverage. "}"#;

fn draft_request(project_id: &str, payload: serde_json::Value) -> Request<Body> {
    Request::post(format!("/v1/agent-scheduler/projects/{project_id}/tasks/draft"))
        .header("content-type", "application/json")
        .body(Body::from(payload.to_string()))
        .unwrap()
}

#[tokio::test]
async fn task_creation_draft_checks_project_before_reaching_model() {
    let app = Router::new().nest(
        "/v1",
        crate::router_with_gateway(Arc::new(StoreBackedAgentSchedulerGateway::default()))
            .layer(axum::Extension(agent_project::default_tenant_scope())),
    );
    let response = app
        .oneshot(draft_request(
            "missing-draft-project",
            json!({"text": "Write a task", "agent_id": "main"}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let bytes = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("project not found"));
}

struct Model {
    output: String,
    calls: Mutex<Vec<(AgentSchedulerContext, GatewayChatStreamRequest)>>,
    cancel: bool,
    started: Notify,
    cancellation: Mutex<Option<CancellationToken>>,
}

impl Model {
    fn new(output: impl Into<String>) -> Self {
        Self {
            output: output.into(),
            calls: Mutex::default(),
            cancel: false,
            started: Notify::new(),
            cancellation: Mutex::default(),
        }
    }
}

#[async_trait::async_trait]
impl TaskCreationDraftRuntime for Model {
    async fn agent(
        &self,
        _context: &AgentSchedulerContext,
        agent_id: &str,
    ) -> Result<TaskCreationDraftAgent, ApiError> {
        use AcpModelSource::{CliLocal, SessionModel};
        use AcpModelSourceCapability::{Supported, Unsupported};

        match agent_id {
            "main" => Ok(TaskCreationDraftAgent::Native),
            "acp-codex" | "acp-limited" => Ok(TaskCreationDraftAgent::Acp {
                backend: "codex".into(),
                capabilities: vec![
                    Supported { source: CliLocal },
                    if agent_id == "acp-codex" {
                        Supported { source: SessionModel }
                    } else {
                        Unsupported {
                            source: SessionModel,
                            reason: AcpModelSourceRejectionReason::UnsupportedCli,
                        }
                    },
                ],
                force_model_selection: false,
            }),
            _ => Err(ApiError::bad_request("unknown or disabled task draft agent")),
        }
    }

    fn bundled_plan_skill(&self) -> Result<&'static str, ApiError> {
        Ok(PLAN_SKILL)
    }

    async fn complete(
        &self,
        context: AgentSchedulerContext,
        request: GatewayChatStreamRequest,
        cancellation: CancellationToken,
    ) -> Result<String, ApiError> {
        self.calls.lock().unwrap().push((context, request));
        if self.cancel {
            *self.cancellation.lock().unwrap() = Some(cancellation.clone());
            self.started.notify_one();
            cancellation.cancelled().await;
        }
        Ok(self.output.clone())
    }
}

struct Fixture {
    _directory: tempfile::TempDir,
    project_id: String,
    context: AgentSchedulerContext,
    model: Arc<Model>,
    gateway: Arc<StoreBackedAgentSchedulerGateway>,
}

impl Fixture {
    async fn new(model: Model) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let project_id = scheduler_project_id(directory.path());
        let context =
            crate::resolve_project_context(agent_project::default_tenant_scope(), &project_id)
                .await
                .unwrap();
        Self {
            _directory: directory,
            project_id,
            context,
            model: Arc::new(model),
            gateway: Arc::new(StoreBackedAgentSchedulerGateway::default()),
        }
    }

    fn app(&self, tenant: TenantScope) -> Router {
        let runtime: Arc<dyn TaskCreationDraftRuntime> = self.model.clone();
        Router::new().nest(
            "/v1",
            crate::router_with_gateway(self.gateway.clone())
                .layer(axum::Extension(tenant))
                .layer(axum::Extension(runtime)),
        )
    }

    async fn submit(&self, payload: serde_json::Value) -> axum::response::Response {
        self.app(agent_project::default_tenant_scope())
            .oneshot(draft_request(&self.project_id, payload))
            .await
            .unwrap()
    }

    fn assert_empty_pool(&self) {
        let store = &self.gateway.store;
        assert!(store.list_tasks(&self.context, AgentTaskFilter::default()).unwrap().is_empty());
        assert!(store.list_events_after(&self.context, None, 1).unwrap().is_empty());
    }
}

async fn body(response: axum::response::Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), 256 * 1024).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn task_creation_draft_denies_private_project_before_model_call() {
    let fixture = Fixture::new(Model::new(SINGLE_TASK)).await;
    let tenant = agent_project::default_tenant_scope();
    let owner = tenant.clone().with_user_id(UserId::new("draft-owner").unwrap());
    let scope = ProjectScope::new(owner, fixture.project_id.as_str().into()).unwrap();
    let store = agent_project::runtime_store().unwrap();
    let access = store.project_access(&scope).unwrap().unwrap();
    store
        .update_project_access(
            &scope,
            serde_json::from_value(json!({
                "expected": access,
                "visibility": "members",
                "members": ["draft-member"],
            }))
            .unwrap(),
        )
        .unwrap();

    let request =
        || draft_request(&fixture.project_id, json!({"text": "Add checks", "agent_id": "main"}));
    let response = fixture.app(tenant.clone()).oneshot(request()).await.unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert!(fixture.model.calls.lock().unwrap().is_empty());
    let member = tenant.with_user_id(UserId::new("draft-member").unwrap());
    assert_eq!(
        fixture.app(member.clone()).oneshot(request()).await.unwrap().status(),
        StatusCode::OK
    );
    let calls = fixture.model.calls.lock().unwrap();
    assert_eq!(calls[0].0.scope().project_scope().tenant_scope(), &member);
    assert_eq!(calls[0].0.project_path(), fixture.context.project_path());
}

#[tokio::test]
async fn task_creation_draft_native_returns_editable_task_and_passes_model_parameters() {
    let fixture = Fixture::new(Model::new(SINGLE_TASK)).await;
    let response = fixture
        .submit(json!({
            "text": "Add checks", "agent_id": "main", "model": "provider/org/model",
            "reasoning_effort": "high",
        }))
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        body(response).await,
        json!({
            "title":"Test permissions", "description":"Add coverage.", "children":[]
        })
    );
    assert_eq!(
        fixture.submit(json!({"text": "Use the default", "agent_id": "main"})).await.status(),
        StatusCode::OK
    );
    let calls = fixture.model.calls.lock().unwrap();
    let (context, request) = &calls[0];
    assert_eq!(context, &fixture.context);
    assert_eq!(request.agent.as_deref(), Some("main"));
    assert_eq!(request.model.as_deref(), Some("provider/org/model"));
    assert_eq!(serde_json::to_value(request.reasoning_effort).unwrap(), "high");
    assert_eq!(calls[1].1.model, None);
    assert!(request.session_id.is_none());
    assert_eq!(request.allowed_tools.as_deref(), Some(&[][..]));
    assert_eq!(request.options.as_ref().unwrap()["disable_tools"], true);
    let prompt = request.messages[0]["content"].as_str().unwrap();
    assert!(prompt.contains("Add checks"));
    assert!(!prompt.contains(PLAN_SKILL));
    fixture.assert_empty_pool();
}

#[tokio::test]
async fn task_creation_draft_acp_passes_cli_local_and_session_model_parameters() {
    let fixture = Fixture::new(Model::new(SINGLE_TASK)).await;
    for payload in [
        json!({"text":"Write a task", "agent_id":"acp-codex", "model_source":"cli_local"}),
        json!({
            "text":"Write a task", "agent_id":"acp-codex", "model_source":"session_model",
            "model":"provider/org/model", "reasoning_effort":"high"
        }),
    ] {
        assert_eq!(fixture.submit(payload).await.status(), StatusCode::OK);
    }
    let calls = fixture.model.calls.lock().unwrap();
    let native = &calls[0].1;
    let managed = &calls[1].1;
    assert!(native.session_id.is_some());
    assert_ne!(native.session_id, managed.session_id);
    assert_eq!(native.acp_model_source, AcpModelSource::CliLocal);
    assert_eq!(native.model, None);
    assert_eq!(managed.acp_model_source, AcpModelSource::SessionModel);
    assert_eq!(managed.model.as_deref(), Some("provider/org/model"));
    assert_eq!(serde_json::to_value(managed.reasoning_effort).unwrap(), "high");
    assert_eq!(managed.acp_allowed_tools.as_deref(), Some(&[][..]));
    let options = managed.options.as_ref().unwrap();
    assert_eq!(options["acp_non_interactive_permissions"], "deny");
    assert_eq!(options["acp_close_client_after_request"], true);
    assert_eq!(options["full_access"], false);
}

#[tokio::test]
async fn task_creation_draft_rejects_disabled_or_inconsistent_model_sources() {
    let fixture = Fixture::new(Model::new(SINGLE_TASK)).await;
    for (agent, source, model, expected_error) in [
        (
            "acp-limited",
            "session_model",
            None,
            AcpModelSourceRejectionReason::UnsupportedCli.message(),
        ),
        (
            "acp-codex",
            "cli_local",
            Some("provider/model"),
            "cli_local uses the ACP host model configuration",
        ),
        ("main", "cli_local", None, "native agents require session_model"),
        ("disabled", "session_model", None, "unknown or disabled task draft agent"),
    ] {
        let response = fixture
            .submit(json!({
                "text":"Write a task", "agent_id":agent, "model_source":source, "model":model
            }))
            .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body(response).await["error"], expected_error);
    }
    assert!(fixture.model.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn task_creation_draft_keeps_references_in_the_preview_with_tools_disabled() {
    let fixture = Fixture::new(Model::new(SINGLE_TASK)).await;
    let response = fixture
        .submit(json!({
            "text": "Write a task",
            "agent_id": "main",
            "references": {
                "tool_ids": ["read"],
                "skill_ids": ["review"],
                "mcp_tool_ids": ["mcp__tracker__list"],
            },
        }))
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let draft: AgentSchedulerTaskCreationDraft = serde_json::from_value(body(response).await).unwrap();
    assert!(draft.description.ends_with("- [[tool:read]]\n- $review\n- [[mcp:mcp__tracker__list]]"));
    let calls = fixture.model.calls.lock().unwrap();
    let request = &calls[0].1;
    let prompt = request.messages[0]["content"].as_str().unwrap();
    for id in ["read", "review", "mcp__tracker__list"] {
        assert!(prompt.contains(&format!("\"{id}\"")));
    }
    assert_eq!(request.allowed_tools.as_deref(), Some(&[][..]));
    assert_eq!(request.acp_allowed_tools.as_deref(), Some(&[][..]));
    assert_eq!(request.options.as_ref().unwrap()["disable_tools"], true);
    fixture.assert_empty_pool();
}

#[tokio::test]
async fn task_creation_draft_bundled_skill_preserves_grandchildren_order_and_phases() {
    let output = json!({
        "title":"Root", "description":"Plan",
        "children":[
            {"title":"First","description":"Prepare","subtask_phase":1,"children":[
                {"title":"Grandchild","description":"Verify","subtask_phase":2}
            ]},
            {"title":"Second","description":"Follow up","subtask_phase":2}
        ]
    });
    let fixture = Fixture::new(Model::new(output.to_string())).await;
    let response = fixture
        .submit(json!({
            "text":"Plan this change", "agent_id":"main", "use_plan_skill":true
        }))
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let draft: AgentSchedulerTaskCreationDraft =
        serde_json::from_value(body(response).await).unwrap();
    assert_eq!(draft.children[0].title, "First");
    assert_eq!(draft.children[1].title, "Second");
    assert_eq!(draft.children[0].subtask_phase, Some(1));
    assert_eq!(draft.children[0].children[0].subtask_phase, Some(2));
    let calls = fixture.model.calls.lock().unwrap();
    assert!(calls[0].1.messages[0]["content"].as_str().unwrap().contains(PLAN_SKILL));
    fixture.assert_empty_pool();
}

#[tokio::test]
async fn task_creation_draft_accepts_json_fences() {
    let draft = json!({
        "title":"创作短篇小说", "description":"## 要求\n写一篇短篇小说。", "children":[]
    });
    for output in [
        format!("```\n{draft}\n```"),
        format!("```json\n{draft}\n```"),
        format!("```JSON\r\n{draft}\r\n```\r\n"),
    ] {
        let fixture = Fixture::new(Model::new(output)).await;
        let response = fixture
            .submit(json!({
                "text":"帮我写一个小说", "agent_id":"main", "model":"shiju/deepseek-v4.1-flash"
            }))
            .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body(response).await, draft);
        fixture.assert_empty_pool();
    }
}

#[tokio::test]
async fn task_creation_draft_rejects_invalid_output_without_writes() {
    let leaf = json!({"title":"Task","description":"Body"});
    let deep = (0..5).fold(
        leaf.clone(),
        |child, _| json!({"title":"Task","description":"Body","children":[child]}),
    );
    for (output, plan) in [
        ("not JSON".to_owned(), true),
        (format!("```json\n{leaf}"), true),
        (format!("```json\n{leaf}\n{leaf}\n```"), true),
        (format!("```json\n[{leaf}]\n```"), true),
        ("x".repeat(crate::MAX_TASK_CREATION_DRAFT_OUTPUT_BYTES + 1), true),
        (json!({"title":" ", "description":"Body"}).to_string(), true),
        (json!({"title":"Task","description":""}).to_string(), true),
        (json!({"title":"Root","description":"Body","subtask_phase":1}).to_string(), true),
        (
            json!({"title":"Root","description":"Body","children":[
                {"title":"Task","description":"Body","subtask_phase":0}
            ]})
            .to_string(),
            true,
        ),
        (deep.to_string(), true),
        (
            json!({"title":"Root","description":"Body","children":vec![leaf.clone();64]})
                .to_string(),
            true,
        ),
        (json!({"title":"Root","description":"Body","children":[leaf]}).to_string(), false),
    ] {
        let fixture = Fixture::new(Model::new(output)).await;
        let response = fixture
            .submit(json!({
                "text":"Write a task", "agent_id":"main", "use_plan_skill":plan
            }))
            .await;
        assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
        assert!(body(response).await["error"].as_str().unwrap().contains("retry"));
        fixture.assert_empty_pool();
    }
}

#[tokio::test]
async fn task_creation_draft_dropped_http_request_cancels_model_without_writes() {
    let mut model = Model::new(SINGLE_TASK);
    model.cancel = true;
    let fixture = Fixture::new(model).await;
    let mut response = Box::pin(fixture.submit(json!({"text":"Write a task", "agent_id":"main"})));
    tokio::select! {
        _ = fixture.model.started.notified() => {}
        _ = &mut response => panic!("HTTP request finished before cancellation"),
    }
    let cancellation = fixture.model.cancellation.lock().unwrap().clone().unwrap();
    drop(response);
    tokio::time::timeout(std::time::Duration::from_secs(1), cancellation.cancelled())
        .await
        .expect("HTTP drop cancels the model");
    fixture.assert_empty_pool();
}

#[tokio::test]
async fn task_board_handoff_e2e_drafts_and_confirms_the_desktop_plan_contract() {
    let contract: serde_json::Value = serde_json::from_str(include_str!(
        "../../api-agent-scheduler/tests/fixtures/task_board_handoff.json"
    ))
    .unwrap();
    let fixture = Fixture::new(Model::new(contract["preview"].to_string())).await;
    let response = fixture.submit(contract["request"].clone()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let mut preview = body(response).await;
    assert_eq!(preview, contract["preview"]);
    assert!(
        fixture.model.calls.lock().unwrap()[0].1.messages[0]["content"]
            .as_str()
            .unwrap()
            .contains(PLAN_SKILL)
    );
    fixture.assert_empty_pool();

    fixture
        .gateway
        .store
        .edit_task_labels(&fixture.context, |labels| {
            labels.push(vw_api_agent_scheduler::AgentSchedulerTaskLabelDto {
                id: contract["label_id"].as_str().unwrap().into(),
                name: "Plan".into(),
                color: "#112233".into(),
                description: String::new(),
                archived: false,
            });
            Ok(())
        })
        .unwrap();

    let task_base = format!("/v1/agent-scheduler/projects/{}/tasks", fixture.project_id);
    let send = |method: axum::http::Method, path: String, payload: serde_json::Value| {
        fixture.app(agent_project::default_tenant_scope()).oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
    };
    let parent_id = "plan-source-task";
    let parent = super::cases::create_task_request(parent_id);
    let response =
        send(axum::http::Method::POST, task_base.clone(), serde_json::to_value(parent).unwrap())
            .await
            .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    for (id, reply_to, comment) in [
        ("discussion", None, "What coverage is missing?"),
        ("source-reply", Some("discussion"), "Add coverage for workflow changes."),
    ] {
        let response = send(
            axum::http::Method::PATCH,
            format!("{task_base}/{parent_id}/detail"),
            json!({"op": "comment", "id": id, "reply_to": reply_to, "body": comment}),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    preview["title"] = contract["edited_title"].clone();
    let confirmation = json!({
        "project_id": fixture.project_id,
        "request_id": uuid::Uuid::new_v4(),
        "draft": preview,
        "label_ids": [contract["label_id"]],
        "details": {"parent_task_id": parent_id, "source_comment_id": "source-reply"},
    });
    let confirm =
        || send(axum::http::Method::POST, format!("{task_base}/tree"), confirmation.clone());
    let response = confirm().await.unwrap();
    let status = response.status();
    let created = body(response).await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let response = confirm().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body(response).await, created);

    let tasks = created["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 3);
    assert_eq!(tasks[0]["title"], contract["edited_title"]);
    assert_eq!(created["root_task_id"], tasks[0]["id"]);
    assert_eq!(tasks[0]["metadata"]["task_board.parent_task_id"], parent_id);
    assert_eq!(
        tasks[0]["metadata"]["task_board.comment_source"],
        json!({"task_id": parent_id, "comment_id": "source-reply"}),
    );
    assert!(
        tasks[0]["metadata"]["prompt"]
            .as_str()
            .unwrap()
            .contains("Add coverage for workflow changes.")
    );
    for (index, phase) in [(1, 1), (2, 2)] {
        assert_eq!(tasks[index]["metadata"]["task_board.parent_task_id"], tasks[index - 1]["id"],);
        assert_eq!(tasks[index]["metadata"]["task_board.subtask_phase"], phase);
    }
    let mut parent = parent_id;
    for (index, task) in tasks.iter().enumerate() {
        let id = task["id"].as_str().unwrap();
        let response = send(
            axum::http::Method::GET,
            format!("{task_base}/{id}/detail"),
            serde_json::Value::Null,
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let detail = body(response).await;
        assert_eq!(detail["parent_task_id"], parent);
        if index > 0 {
            assert_eq!(detail["subtask_phase"], index);
        }
        if let Some(child) = tasks.get(index + 1) {
            assert_eq!(detail["child_task_ids"], json!([child["id"]]));
        }
        parent = id;
    }
    let stored =
        fixture.gateway.store.list_tasks(&fixture.context, AgentTaskFilter::default()).unwrap();
    assert_eq!(stored.len(), 4);
    for task in stored {
        for key in ["agent_id", "model", "model_source", "reasoning_effort", "use_plan_skill"] {
            assert!(task.metadata.get(key).is_none());
        }
    }
}

#[tokio::test]
async fn acp_native_16_draft_retry_and_tree_keep_selection_private_and_read_only() {
    let fixture = Fixture::new(Model::new(SINGLE_TASK)).await;
    let selection = json!({"backend":"codex","values":[
        {"address":"model","value":"团队/模型 A"},
        {"address":{"config":"effort"},"value":"high"}
    ]});
    let mut payload = json!({
        "agent_id":"acp-codex", "text":"Plan", "model_source":"cli_local",
        "references":{"skill_ids":["review"]}, "acp_native_selection":selection
    });
    let tree_fixture = Fixture::new(Model::new(json!({
        "title":"Root","description":"Plan",
        "children":[{"title":"First","description":"Prepare","subtask_phase":1}]
    }).to_string())).await;
    for tree in [false, false, true] {
        let fixture = if tree { &tree_fixture } else { &fixture };
        payload["use_plan_skill"] = json!(tree);
        let response = fixture.submit(payload.clone()).await;
        assert_eq!(response.status(), StatusCode::OK);
        let draft = body(response).await;
        assert!(draft.get("acp_native_selection").is_none());
        if tree {
            assert_eq!(draft["children"][0]["subtask_phase"], 1);
        }
        assert!(draft["description"].as_str().unwrap().contains("$review"));
    }
    for patch in [
        json!({"model":"provider/model"}), json!({"model_source":"session_model"}),
        json!({"acp_native_selection":{"backend":"other","values":selection["values"]}}),
        json!({"acp_native_selection":{"backend":"codex","values":[
            {"address":{"config":"permission_mode"},"value":"approve-all"}
        ]}}),
        json!({"acp_session_config":{"sandbox":"off"}}),
    ] {
        let mut invalid = payload.clone();
        invalid.as_object_mut().unwrap().extend(patch.as_object().unwrap().clone());
        assert!(fixture.submit(invalid).await.status().is_client_error());
    }
    let calls = fixture.model.calls.lock().unwrap();
    let trees = tree_fixture.model.calls.lock().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(trees.len(), 1);
    assert_ne!(calls[0].1.session_id, calls[1].1.session_id);
    tree_fixture.assert_empty_pool();
    for (index, (_, request)) in calls.iter().chain(trees.iter()).enumerate() {
        assert_eq!(request.options.as_ref().unwrap()["acp_native_selection"], selection);
        assert_eq!(request.options.as_ref().unwrap()["full_access"], false);
        assert_eq!(request.acp_allowed_tools.as_deref(), Some(&[][..]));
        assert!(request.model.is_none() && request.reasoning_effort.is_none());
        assert_eq!(request.messages[0]["content"].as_str().unwrap().contains(PLAN_SKILL), index == 2);
    }
    fixture.assert_empty_pool();
}

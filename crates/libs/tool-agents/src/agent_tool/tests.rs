use super::*;
use crate::app::agent::config::DelegateAgentConfig;
use crate::app::agent::tools::context::{ToolUseContext, scope_tool_use_context};
use crate::app::agent::tools::traits::Tool;
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tokio::sync::oneshot;

struct DropSignal(Option<oneshot::Sender<()>>);

impl Drop for DropSignal {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.send(());
        }
    }
}

async fn create_parent(directory: String) -> crate::session::session::Info {
    crate::app::agent::project::instance::provide(directory.clone(), None, move || {
        Box::pin(async move {
            crate::session::session::create_next(crate::session::session::CreateInput {
                parent_id: None,
                title: Some("AgentTool parent".to_string()),
                directory,
                permission: None,
            })
            .await
        })
    })
    .await
    .expect("project context should initialize")
    .expect("parent session should persist")
}

async fn load_session(directory: String, session_id: String) -> crate::session::session::Info {
    crate::app::agent::project::instance::provide(directory, None, move || {
        Box::pin(async move { crate::session::session::get(&session_id).await })
    })
    .await
    .expect("project context should initialize")
    .expect("session should persist")
}

async fn assert_child_publication(directory: &str, child: &str, published: bool) {
    let info = load_session(directory.to_owned(), child.to_owned()).await;
    let tenant = crate::session::ui_store::current_tenant_scope();
    let listed = crate::session::ui_store::load_agent_sessions_scoped_for_tenant(
        &tenant,
        Some(&info.project_id),
    );
    assert!(info.is_agent_tool());
    assert_eq!(info.is_first_response_pending(), !published, "child title: {:?}", info.title);
    assert_eq!(
        crate::session::ui_store::has_committed_first_response(&tenant, &info.project_id, child)
            .unwrap(),
        published,
    );
    assert_eq!(listed.iter().filter(|session| session.id == child).count(), usize::from(published));
    if !published {
        assert!(info.title.is_empty());
    }
}

fn build_tool_with_agents(agents: HashMap<String, DelegateAgentConfig>) -> AgentTool {
    AgentTool::new(agents, None, std::path::PathBuf::new())
}

fn build_tool() -> AgentTool {
    build_tool_with_agents(HashMap::from([("writer".to_string(), DelegateAgentConfig::default())]))
}

fn build_persistent_tool<F>(
    parent_session_id: String,
    directory: String,
    execute_stream: F,
) -> AgentTool
where
    F: Fn(
            vw_api_chat::chat::GatewayChatStreamRequest,
        ) -> futures_util::future::BoxFuture<
            'static,
            Result<
                crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected,
                crate::gateway::ApiError,
            >,
        > + Send
        + Sync
        + 'static,
{
    let agents = HashMap::from([("writer".to_string(), DelegateAgentConfig::default())]);
    let execute_stream = Arc::new(execute_stream);
    AgentTool::new(agents, Some(parent_session_id), directory.into())
        .with_child_agent_stream_executor(execute_stream)
}

#[tokio::test(flavor = "current_thread")]
async fn child_first_response_run_waits_for_persistent_child_session() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let (started_tx, started_rx) = oneshot::channel();
    let (release_tx, release_rx) = oneshot::channel();
    let completed = Arc::new(AtomicBool::new(false));
    let completed_in_executor = completed.clone();
    let coordinator = crate::session::child_agent::coordinator::ChildAgentCoordinator::new(8);
    let release_rx = Arc::new(tokio::sync::Mutex::new(Some(release_rx)));
    let started_tx = Arc::new(std::sync::Mutex::new(Some(started_tx)));
    let tool = build_persistent_tool(parent.id.clone(), directory.clone(), move |request| {
        let release_rx = release_rx.clone();
        let started_tx = started_tx.clone();
        let completed = completed_in_executor.clone();
        Box::pin(async move {
            started_tx
                .lock()
                .expect("started lock")
                .take()
                .expect("one child")
                .send(request.session_id.unwrap().0)
                .expect("executor should start");
            release_rx
                .lock()
                .await
                .take()
                .expect("one child")
                .await
                .expect("release child executor");
            completed.store(true, Ordering::SeqCst);
            Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                output: "child completed".to_string(),
                message_id: None,
                parent_message_id: None,
            })
        })
    })
    .with_coordinator(coordinator.clone());

    let task = tokio::spawn(async move {
        tool.execute(json!({"action": "run", "agent": "writer", "prompt": "inspect"})).await
    });
    let running_child = started_rx.await.expect("AgentTool should start child stream");
    assert_child_publication(&directory, &running_child, false).await;
    assert!(!task.is_finished(), "AgentTool must wait for child completion");
    release_tx.send(()).expect("release child executor");
    let result = task.await.expect("launch task should join").expect("launch should return");
    let body: serde_json::Value = serde_json::from_str(&result.output).expect("structured result");

    assert!(completed.load(Ordering::SeqCst));
    assert!(result.success);
    assert_eq!(body["parent_session_id"], parent.id);
    assert_ne!(body["child_session_id"], parent.id);
    assert_eq!(body["terminal_state"], "succeeded");
    assert_eq!(body["output"], "child completed");
    let child_session_id = body["child_session_id"].as_str().expect("child session ID");
    assert_eq!(child_session_id, running_child);
    assert_child_publication(&directory, child_session_id, true).await;
    let snapshots = coordinator
        .snapshots(&parent.id, &[child_session_id.to_string()])
        .expect("foreground child should be tracked");
    assert_eq!(
        snapshots[0].state,
        crate::session::child_agent::coordinator::ChildAgentTaskState::Succeeded
    );
}

#[tokio::test(flavor = "current_thread")]
async fn run_leaves_model_selection_to_child_agent_config() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let tool = build_persistent_tool(parent.id, directory, |request| {
        Box::pin(async move {
            assert_eq!(request.model, None);
            Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                output: "child completed".to_string(),
                message_id: None,
                parent_message_id: None,
            })
        })
    });

    let result = tool
        .execute(json!({"action": "run", "agent": "writer", "prompt": "inspect"}))
        .await
        .expect("child run should complete");

    assert!(result.success);
}

#[tokio::test(flavor = "current_thread")]
async fn main_child_inherits_parent_provider_and_model_as_one_reference() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let agents = HashMap::from([(
        "main".to_string(),
        DelegateAgentConfig {
            provider: "alibaba-cn".to_string(),
            model: "qwen3.7-plus".to_string(),
            ..DelegateAgentConfig::default()
        },
    )]);
    let tool = AgentTool::new(agents, Some(parent.id.clone()), directory.clone().into())
        .with_child_agent_stream_executor(Arc::new(|request| {
            Box::pin(async move {
                assert_eq!(request.model.as_deref(), Some("token-plan/qwen3.7-plus"));
                Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                    output: "child completed".to_string(),
                    message_id: None,
                    parent_message_id: None,
                })
            })
        }));
    let context = Arc::new(
        ToolUseContext::new(&parent.id, Some(directory))
            .with_provider("token-plan")
            .with_model("qwen3.7-plus"),
    );

    let result = scope_tool_use_context(
        context,
        tool.execute(json!({"action": "run", "agent": "main", "prompt": "inspect"})),
    )
    .await
    .expect("child run should complete");

    assert!(result.success);
}

#[tokio::test(flavor = "current_thread")]
async fn agent_tool_registers_only_configured_tools_in_child_request() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let agents = HashMap::from([(
        "writer".to_string(),
        DelegateAgentConfig {
            allowed_tools: vec!["file_read".to_string()],
            ..DelegateAgentConfig::default()
        },
    )]);
    let tool = AgentTool::new(agents, Some(parent.id.clone()), directory.clone().into())
        .with_child_agent_stream_executor(Arc::new(|request| {
            Box::pin(async move {
                assert_eq!(request.allowed_tools, Some(vec!["file_read".to_string()]));
                let options = request.options.expect("child skill policy options");
                assert!(options.get("delegate_tool_policy").is_none());
                Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                    output: "child completed".to_string(),
                    message_id: None,
                    parent_message_id: None,
                })
            })
        }));
    let context = Arc::new(ToolUseContext::new(&parent.id, Some(directory)));

    let result = scope_tool_use_context(
        context,
        tool.execute(json!({"action": "run", "agent": "writer", "prompt": "inspect"})),
    )
    .await
    .expect("child run should complete");

    assert!(result.success);
}

#[test]
fn forced_child_request_model_overrides_parent_selection() {
    let agent = DelegateAgentConfig {
        provider: "token-plan".to_string(),
        model: "qwen3.7-plus".to_string(),
        force_model_selection: true,
        ..DelegateAgentConfig::default()
    };

    assert_eq!(
        AgentTool::model_for_child_request(&agent),
        Some("token-plan/qwen3.7-plus".to_string())
    );
}

#[tokio::test(flavor = "current_thread")]
async fn child_first_response_launch_returns_running_and_wait_observes_publication() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let started = Arc::new(tokio::sync::Notify::new());
    let release = Arc::new(tokio::sync::Notify::new());
    let started_in_executor = started.clone();
    let release_in_executor = release.clone();
    let coordinator = crate::session::child_agent::coordinator::ChildAgentCoordinator::new(8);
    let launcher = build_persistent_tool(parent.id.clone(), directory.clone(), move |_request| {
        let started = started_in_executor.clone();
        let release = release_in_executor.clone();
        Box::pin(async move {
            started.notify_one();
            release.notified().await;
            Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                output: "background complete".to_string(),
                message_id: None,
                parent_message_id: None,
            })
        })
    })
    .with_coordinator(coordinator.clone());
    let controller = AgentTool::new(
        HashMap::from([("writer".to_string(), DelegateAgentConfig::default())]),
        Some(parent.id.clone()),
        directory.clone().into(),
    )
    .with_coordinator(coordinator);

    let launch = tokio::time::timeout(
        std::time::Duration::from_millis(200),
        launcher.execute(json!({
            "action": "launch",
            "agent": "writer",
            "prompt": "inspect in background"
        })),
    )
    .await
    .expect("background launch should return before the child completes")
    .expect("launch should succeed");
    let launch_body: serde_json::Value =
        serde_json::from_str(&launch.output).expect("structured launch result");
    assert_eq!(launch_body["state"], "running");
    let child_session_id =
        launch_body["child_session_id"].as_str().expect("child session ID").to_string();
    tokio::time::timeout(std::time::Duration::from_millis(200), started.notified())
        .await
        .expect("background child should start");

    assert_eq!(launch_body["task"], "inspect in background");
    assert_child_publication(&directory, &child_session_id, false).await;
    release.notify_one();
    let waited = controller
        .execute(json!({
            "action": "wait",
            "child_session_ids": [child_session_id],
            "condition": "all",
            "timeout_ms": 1_000
        }))
        .await
        .expect("wait should succeed");
    let wait_body: serde_json::Value =
        serde_json::from_str(&waited.output).expect("structured wait result");

    assert_eq!(wait_body["timed_out"], false);
    assert_eq!(wait_body["tasks"][0]["state"], "succeeded");
    assert_eq!(wait_body["tasks"][0]["output"], "background complete");
    assert_child_publication(&directory, &child_session_id, true).await;
    controller.coordinator().cancel(&parent.id, &child_session_id).unwrap();
}

#[tokio::test]
async fn status_wait_timeout_and_stop_are_scoped_to_the_parent_session() {
    let coordinator = crate::session::child_agent::coordinator::ChildAgentCoordinator::new(8);
    let owned_cancellation = coordinator
        .register("parent-1", "child-owned", "writer", "owned task")
        .expect("owned task should register");
    coordinator.mark_running("parent-1", "child-owned").expect("owned task should start");
    coordinator
        .register("parent-2", "child-foreign", "writer", "foreign task")
        .expect("foreign task should register");
    let tool = AgentTool::new(
        HashMap::from([("writer".to_string(), DelegateAgentConfig::default())]),
        Some("parent-1".to_string()),
        std::path::PathBuf::new(),
    )
    .with_coordinator(coordinator);

    let status = tool.execute(json!({"action": "status"})).await.expect("status should succeed");
    let status_body: Value = serde_json::from_str(&status.output).expect("status result");
    assert_eq!(status_body["tasks"].as_array().expect("tasks").len(), 1);
    assert_eq!(status_body["tasks"][0]["child_session_id"], "child-owned");

    let waited = tool
        .execute(json!({
            "action": "wait",
            "child_session_id": "child-owned",
            "timeout_ms": 1
        }))
        .await
        .expect("wait should return a timeout snapshot");
    let wait_body: Value = serde_json::from_str(&waited.output).expect("wait result");
    assert_eq!(wait_body["timed_out"], true);
    assert_eq!(wait_body["tasks"][0]["state"], "running");

    let stopped = tool
        .execute(json!({"action": "stop", "child_session_ids": ["child-owned"]}))
        .await
        .expect("stop should succeed");
    let stop_body: Value = serde_json::from_str(&stopped.output).expect("stop result");
    assert_eq!(stop_body["tasks"][0]["state"], "cancelled");
    assert!(owned_cancellation.is_cancelled());

    let foreign_error = tool
        .execute(json!({"action": "status", "child_session_id": "child-foreign"}))
        .await
        .expect_err("another parent's child must not be visible");
    assert!(foreign_error.to_string().contains("does not belong to parent"));
}

#[tokio::test(flavor = "current_thread")]
async fn concurrent_runs_respect_configured_limit() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let active = Arc::new(AtomicUsize::new(0));
    let max_active = Arc::new(AtomicUsize::new(0));
    let active_in_executor = active.clone();
    let max_active_in_executor = max_active.clone();
    let tool = Arc::new(
        build_persistent_tool(parent.id, directory, move |_request| {
            let active = active_in_executor.clone();
            let max_active = max_active_in_executor.clone();
            Box::pin(async move {
                let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                max_active.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                active.fetch_sub(1, Ordering::SeqCst);
                Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                    output: "done".to_string(),
                    message_id: None,
                    parent_message_id: None,
                })
            })
        })
        .with_max_parallel_subagents(2),
    );

    let tasks = (0..5)
        .map(|index| {
            let tool = tool.clone();
            tokio::spawn(async move {
                tool.execute(json!({
                    "action": "run",
                    "agent": "writer",
                    "prompt": format!("task {index}")
                }))
                .await
            })
        })
        .collect::<Vec<_>>();
    for task in tasks {
        task.await.expect("launch task should join").expect("launch should return");
    }

    assert_eq!(max_active.load(Ordering::SeqCst), 2);
}

#[tokio::test(flavor = "current_thread")]
async fn background_launches_respect_active_subagent_limit() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let started = Arc::new(tokio::sync::Notify::new());
    let release = Arc::new(tokio::sync::Notify::new());
    let launches = Arc::new(AtomicUsize::new(0));
    let created_count = Arc::new(AtomicUsize::new(0));
    let started_in_executor = started.clone();
    let release_in_executor = release.clone();
    let launches_in_executor = launches.clone();
    let created_count_in_callback = created_count.clone();
    let tool = build_persistent_tool(parent.id.clone(), directory, move |_request| {
        let started = started_in_executor.clone();
        let release = release_in_executor.clone();
        let launches = launches_in_executor.clone();
        Box::pin(async move {
            if launches.fetch_add(1, Ordering::SeqCst) == 0 {
                started.notify_one();
                release.notified().await;
            }
            Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                output: "child completed".to_string(),
                message_id: None,
                parent_message_id: None,
            })
        })
    })
    .with_max_parallel_subagents(1)
    .with_child_session_created_callback(Arc::new(move |_created| {
        created_count_in_callback.fetch_add(1, Ordering::SeqCst);
    }));

    let first = tool
        .execute(json!({"action": "launch", "agent": "writer", "prompt": "first"}))
        .await
        .expect("first background launch should return");
    let first_body: Value = serde_json::from_str(&first.output).expect("first launch result");
    let first_child_session_id =
        first_body["child_session_id"].as_str().expect("first child session ID").to_string();
    tokio::time::timeout(std::time::Duration::from_millis(200), started.notified())
        .await
        .expect("first background child should start");

    let rejected = tool
        .execute(json!({"action": "launch", "agent": "writer", "prompt": "second"}))
        .await
        .expect("capacity rejection should return a tool result");

    assert!(!rejected.success);
    assert!(rejected.error.as_deref().is_some_and(|error| error.contains("active subagent limit")));
    assert_eq!(
        created_count.load(Ordering::SeqCst),
        1,
        "a rejected launch must not create a child session"
    );

    release.notify_one();
    let waited = tool
        .execute(json!({
            "action": "wait",
            "child_session_id": first_child_session_id,
            "timeout_ms": 1_000
        }))
        .await
        .expect("first child should complete");
    let waited_body: Value = serde_json::from_str(&waited.output).expect("wait result");
    assert_eq!(waited_body["tasks"][0]["state"], "succeeded");

    let restarted = tokio::time::timeout(std::time::Duration::from_millis(200), async {
        loop {
            let result = tool
                .execute(json!({"action": "launch", "agent": "writer", "prompt": "third"}))
                .await?;
            if result.success {
                return Ok::<_, anyhow::Error>(result);
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("completed background child should release capacity")
    .expect("restart should return a tool result");
    assert!(restarted.success);
}

#[tokio::test(flavor = "current_thread")]
async fn cancelled_background_launch_releases_parallel_permit() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let started = Arc::new(tokio::sync::Notify::new());
    let launches = Arc::new(AtomicUsize::new(0));
    let (cancelled_tx, cancelled_rx) = oneshot::channel();
    let cancelled_tx = Arc::new(std::sync::Mutex::new(Some(cancelled_tx)));
    let started_in_executor = started.clone();
    let launches_in_executor = launches.clone();
    let cancelled_tx_in_executor = cancelled_tx.clone();
    let tool = Arc::new(
        build_persistent_tool(parent.id.clone(), directory, move |_request| {
            let started = started_in_executor.clone();
            let launches = launches_in_executor.clone();
            let cancelled_tx = cancelled_tx_in_executor.clone();
            Box::pin(async move {
                if launches.fetch_add(1, Ordering::SeqCst) == 0 {
                    let _cancelled =
                        DropSignal(cancelled_tx.lock().expect("cancelled signal lock").take());
                    started.notify_one();
                    std::future::pending::<()>().await;
                }
                Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                    output: "child completed".to_string(),
                    message_id: None,
                    parent_message_id: None,
                })
            })
        })
        .with_max_parallel_subagents(1),
    );

    let launched = tool
        .execute(json!({"action": "launch", "agent": "writer", "prompt": "background"}))
        .await
        .expect("background launch should return");
    let launched_body: Value = serde_json::from_str(&launched.output).expect("launch result");
    let child_session_id =
        launched_body["child_session_id"].as_str().expect("child session ID").to_string();
    tokio::time::timeout(std::time::Duration::from_millis(200), started.notified())
        .await
        .expect("background child should start");

    let run_tool = tool.clone();
    let foreground = tokio::spawn(async move {
        run_tool.execute(json!({"action": "run", "agent": "writer", "prompt": "foreground"})).await
    });
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    assert!(!foreground.is_finished(), "run must share the active background child limit");

    tool.execute(json!({"action": "stop", "child_session_id": child_session_id}))
        .await
        .expect("stop should cancel the background child");
    tokio::time::timeout(std::time::Duration::from_millis(200), cancelled_rx)
        .await
        .expect("background executor should be cancelled")
        .expect("cancellation signal should be sent");

    let foreground = tokio::time::timeout(std::time::Duration::from_millis(200), foreground)
        .await
        .expect("cancellation should release the permit for run")
        .expect("foreground task should join")
        .expect("foreground run should return");
    assert!(foreground.success);
}

#[tokio::test(flavor = "current_thread")]
async fn launch_rejects_session_depth_at_agent_limit() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    let directory = workspace.path().to_string_lossy().to_string();
    let root = create_parent(directory.clone()).await;
    let directory_for_chain = directory.clone();
    let root_id = root.id.clone();
    let grandchild =
        crate::app::agent::project::instance::provide(directory.clone(), None, move || {
            Box::pin(async move {
                let child =
                    crate::session::session::create_next(crate::session::session::CreateInput {
                        parent_id: Some(root_id),
                        title: Some("child".to_string()),
                        directory: directory_for_chain.clone(),
                        permission: None,
                    })
                    .await?;
                crate::session::session::create_next(crate::session::session::CreateInput {
                    parent_id: Some(child.id),
                    title: Some("grandchild".to_string()),
                    directory: directory_for_chain,
                    permission: None,
                })
                .await
            })
        })
        .await
        .expect("project context should initialize")
        .expect("session chain should persist");
    let executor_called = Arc::new(AtomicBool::new(false));
    let executor_called_in_tool = executor_called.clone();
    let agents = HashMap::from([(
        "main".to_string(),
        DelegateAgentConfig { max_depth: 2, ..DelegateAgentConfig::default() },
    )]);
    let tool = AgentTool::new(agents, Some(grandchild.id), directory.into())
        .with_child_agent_stream_executor(Arc::new(move |_request| {
            executor_called_in_tool.store(true, Ordering::SeqCst);
            Box::pin(async move {
                Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                    output: "should not run".to_string(),
                    message_id: None,
                    parent_message_id: None,
                })
            })
        }));

    let result = tool
        .execute(json!({"action": "launch", "agent": "main", "prompt": "recurse"}))
        .await
        .expect("depth rejection should return a tool result");

    assert!(!result.success);
    assert!(result.error.expect("depth error").contains("depth limit reached"));
    assert!(!executor_called.load(Ordering::SeqCst));
}

#[tokio::test(flavor = "current_thread")]
async fn launch_rejects_task_already_assigned_to_an_ancestor() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    let directory = workspace.path().to_string_lossy().to_string();
    let root = create_parent(directory.clone()).await;
    let directory_for_child = directory.clone();
    let root_id = root.id.clone();
    let child = crate::app::agent::project::instance::provide(directory.clone(), None, move || {
        Box::pin(async move {
            crate::session::session::create_next(crate::session::session::CreateInput {
                parent_id: Some(root_id),
                title: Some("child".to_string()),
                directory: directory_for_child,
                permission: None,
            })
            .await
        })
    })
    .await
    .expect("project context should initialize")
    .expect("child session should persist");
    let coordinator = crate::session::child_agent::coordinator::ChildAgentCoordinator::new(8);
    coordinator
        .register(&root.id, &child.id, "writer", "Inspect the session lifecycle")
        .expect("ancestor task should register");
    let executor_called = Arc::new(AtomicBool::new(false));
    let executor_called_in_tool = executor_called.clone();
    let tool = AgentTool::new(
        HashMap::from([("writer".to_string(), DelegateAgentConfig::default())]),
        Some(child.id.clone()),
        directory.into(),
    )
    .with_coordinator(coordinator.clone())
    .with_child_agent_stream_executor(Arc::new(move |_request| {
        executor_called_in_tool.store(true, Ordering::SeqCst);
        Box::pin(async move {
            Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                output: "should not run".to_string(),
                message_id: None,
                parent_message_id: None,
            })
        })
    }));

    let result = tool
        .execute(json!({
            "action": "launch",
            "agent": "writer",
            "prompt": "  INSPECT   THE SESSION LIFECYCLE "
        }))
        .await
        .expect("duplicate delegation should return a tool result");

    assert!(!result.success);
    assert!(result.error.expect("duplicate delegation error").contains("matches ancestor session"));
    assert!(!executor_called.load(Ordering::SeqCst));
    assert!(
        coordinator
            .snapshots(&child.id, &[])
            .expect("child task list should remain readable")
            .is_empty(),
        "duplicate rejection must happen before a grandchild is registered"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn completed_launch_render_metadata_retains_child_session_id() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let tool = build_persistent_tool(parent.id.clone(), directory, |_request| {
        Box::pin(async move {
            Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                output: "child completed".to_string(),
                message_id: None,
                parent_message_id: None,
            })
        })
    });

    let result = tool
        .execute(json!({"action": "run", "agent": "writer", "prompt": "inspect"}))
        .await
        .expect("launch should return");
    let lifted = ToolCallResult::from_legacy_result(result);
    let hint = tool.render_hint(&lifted).expect("AgentTool render metadata");
    let output: Value =
        serde_json::from_str(lifted.data["output"].as_str().expect("structured output"))
            .expect("parse output");

    assert_eq!(hint.metadata["parent_session_id"], parent.id);
    assert_eq!(hint.metadata["child_session_id"], output["child_session_id"]);
    assert_eq!(hint.metadata["agent"], "writer");
    assert_eq!(hint.metadata["task"], "inspect");
}

#[test]
fn single_task_status_render_metadata_retains_child_session_id() {
    let tool = build_tool();
    let lifted = ToolCallResult::from_legacy_result(ToolResult {
        success: true,
        output: json!({
            "action": "status",
            "tasks": [{
                "parent_session_id": "parent",
                "child_session_id": "child",
                "agent": "writer",
                "task": "inspect",
                "state": "running",
            }],
        })
        .to_string(),
        error: None,
    });
    let hint = tool.render_hint(&lifted).expect("single task render metadata");

    assert_eq!(hint.metadata["parent_session_id"], "parent");
    assert_eq!(hint.metadata["child_session_id"], "child");
    assert_eq!(hint.metadata["agent"], "writer");
    assert_eq!(hint.summary.as_deref(), Some("inspect"));
}

#[tokio::test(flavor = "current_thread")]
async fn agent_tool_running_event_exposes_persistent_child_before_completion() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let (started_tx, started_rx) = oneshot::channel();
    let (release_tx, release_rx) = oneshot::channel();
    let release_rx = Arc::new(tokio::sync::Mutex::new(Some(release_rx)));
    let started_tx = Arc::new(std::sync::Mutex::new(Some(started_tx)));
    let (created_tx, created_rx) = oneshot::channel();
    let created_tx = Arc::new(std::sync::Mutex::new(Some(created_tx)));
    let tool = build_persistent_tool(parent.id.clone(), directory.clone(), move |_request| {
        let release_rx = release_rx.clone();
        let started_tx = started_tx.clone();
        Box::pin(async move {
            started_tx
                .lock()
                .expect("started lock")
                .take()
                .expect("one child")
                .send(())
                .expect("executor should start");
            release_rx
                .lock()
                .await
                .take()
                .expect("one child")
                .await
                .expect("release child executor");
            Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                output: "child completed".to_string(),
                message_id: None,
                parent_message_id: None,
            })
        })
    })
    .with_child_session_created_callback(Arc::new(move |created| {
        created_tx
            .lock()
            .expect("created lock")
            .take()
            .expect("one child")
            .send(created)
            .expect("report child creation");
    }));

    let task = tokio::spawn(async move {
        tool.execute(json!({
            "action": "run",
            "agent": "writer",
            "prompt": "inspect the persistent child"
        }))
        .await
    });
    let created = created_rx.await.expect("running event should arrive");
    assert!(!task.is_finished(), "running event must arrive before completion");
    assert_eq!(created.parent_session_id, parent.id);
    assert_eq!(created.agent, "writer");
    assert_eq!(created.task, "inspect the persistent child");
    let child = load_session(directory, created.child_session_id.clone()).await;
    assert_eq!(child.parent_id.as_deref(), Some(parent.id.as_str()));

    started_rx.await.expect("child executor should start");
    release_tx.send(()).expect("release child executor");
    let result = task.await.expect("launch task should join").expect("launch should return");
    let body: Value = serde_json::from_str(&result.output).expect("structured result");
    assert_eq!(body["child_session_id"], created.child_session_id);
}

#[tokio::test(flavor = "current_thread")]
async fn failed_launch_allows_new_child_session_attempt() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let created_ids = Arc::new(std::sync::Mutex::new(Vec::new()));
    let created_ids_in_tool = created_ids.clone();
    let tool = build_persistent_tool(parent.id.clone(), directory, |_request| {
        Box::pin(async move { Err(crate::gateway::ApiError::internal("provider unavailable")) })
    })
    .with_child_session_created_callback(Arc::new(move |created| {
        created_ids_in_tool.lock().expect("created ids lock").push(created.child_session_id);
    }));

    let first = tool
        .execute(json!({"action": "run", "agent": "writer", "prompt": "inspect"}))
        .await
        .expect("failed child should produce a tool result");
    let second = tool
        .execute(json!({"action": "run", "agent": "writer", "prompt": "inspect again"}))
        .await
        .expect("new attempt should produce a tool result");
    let first_body: serde_json::Value = serde_json::from_str(&first.output).expect("first result");
    let second_body: serde_json::Value =
        serde_json::from_str(&second.output).expect("second result");

    assert!(!first.success);
    assert!(!second.success);
    assert_eq!(first_body["parent_session_id"], parent.id);
    assert_eq!(first_body["terminal_state"], "failed");
    assert!(
        first_body["error"].as_str().is_some_and(|error| error.contains("provider unavailable"))
    );
    assert_ne!(first_body["child_session_id"], second_body["child_session_id"]);
    let created_ids = created_ids.lock().expect("created ids lock");
    assert_eq!(first_body["child_session_id"], created_ids[0]);
    assert_eq!(second_body["child_session_id"], created_ids[1]);
}

#[tokio::test]
async fn agcollab_capacity_shared_across_instances() {
    let workspace = tempfile::tempdir().unwrap();
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let make_tool = || {
        build_persistent_tool(parent.id.clone(), directory.clone(), |_| {
            Box::pin(std::future::pending())
        })
    };
    let first = make_tool();
    let second = make_tool();
    let mut ids = Vec::new();
    for index in 0..config_agent::DEFAULT_MAX_PARALLEL_SUBAGENTS {
        let result = first
            .execute(json!({"action":"launch", "agent":"writer", "prompt":format!("task {index}")}))
            .await
            .unwrap();
        assert!(result.success);
        let body: Value = serde_json::from_str(&result.output).unwrap();
        ids.push(body["child_session_id"].as_str().unwrap().to_string());
    }
    let result = second
        .execute(json!({"action":"launch", "agent":"writer", "prompt":"overflow"}))
        .await
        .unwrap();
    let nested = build_persistent_tool(ids[0].clone(), directory.clone(), |_| {
        Box::pin(std::future::pending())
    });
    let nested_result = nested
        .execute(json!({"action":"launch", "agent":"writer", "prompt":"nested overflow"}))
        .await
        .unwrap();
    assert!(!nested_result.success, "nested tasks must use root capacity");
    if result.success {
        let body: Value = serde_json::from_str(&result.output).unwrap();
        ids.push(body["child_session_id"].as_str().unwrap().to_string());
    }
    first.execute(json!({"action":"stop", "child_session_ids":ids})).await.unwrap();
    assert!(!result.success, "a second tool instance bypassed the team capacity");
}

#[tokio::test]
async fn agcollab_approved_children_overlap_execution() {
    let workspace = tempfile::tempdir().unwrap();
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let barrier = Arc::new(tokio::sync::Barrier::new(3));
    let make = || {
        let barrier = barrier.clone();
        build_persistent_tool(parent.id.clone(), directory.clone(), move |_| {
            let barrier = barrier.clone();
            Box::pin(async move {
                barrier.wait().await;
                Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                    output: "complete".into(),
                    message_id: None,
                    parent_message_id: None,
                })
            })
        })
    };
    let first = make();
    let second = make();
    let one = first.execute(json!({"action":"run", "agent":"writer", "prompt":"first"}));
    let two = second.execute(json!({"action":"run", "agent":"writer", "prompt":"second"}));
    let joined = async { tokio::join!(one, two, barrier.wait()) };
    let (one, two, _) = tokio::time::timeout(Duration::from_secs(10), joined).await.unwrap();
    assert!(one.unwrap().success);
    assert!(two.unwrap().success);
}

#[tokio::test]
async fn agcollab_parent_future_drop_cleans_execution() {
    let workspace = tempfile::tempdir().unwrap();
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let started = Arc::new(tokio::sync::Notify::new());
    let signal = started.clone();
    let coordinator = ChildAgentCoordinator::new(8);
    let tool = build_persistent_tool(parent.id.clone(), directory, move |_| {
        let signal = signal.clone();
        Box::pin(async move {
            signal.notify_one();
            std::future::pending().await
        })
    })
    .with_coordinator(coordinator.clone());
    let running = tokio::spawn(async move {
        tool.execute(json!({"action":"run", "agent":"writer", "prompt":"cancelled foreground"}))
            .await
    });
    tokio::time::timeout(Duration::from_secs(10), started.notified()).await.unwrap();
    running.abort();
    assert!(running.await.unwrap_err().is_cancelled());
    let tasks = coordinator.snapshots(&parent.id, &[]).unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(
        tasks[0].state,
        crate::session::child_agent::coordinator::ChildAgentTaskState::Cancelled
    );
    assert_eq!(
        coordinator.team_capacity(&parent.id).available_permits(),
        config_agent::DEFAULT_MAX_PARALLEL_SUBAGENTS
    );
}

#[test]
fn agcollab_execution_guard_drop_releases_and_cancels_task() {
    let coordinator = ChildAgentCoordinator::new(8);
    coordinator.register("root", "child", "writer", "cleanup").unwrap();
    let capacity = coordinator.team_capacity("root");
    let guard = ChildExecutionGuard::new(
        coordinator.clone().into(),
        "root".into(),
        "child".into(),
        capacity.clone().try_acquire_owned().unwrap(),
    );
    drop(guard);
    assert_eq!(capacity.available_permits(), config_agent::DEFAULT_MAX_PARALLEL_SUBAGENTS);
    assert_eq!(
        coordinator.snapshots("root", &[]).unwrap()[0].state,
        crate::session::child_agent::coordinator::ChildAgentTaskState::Cancelled
    );
}

#[tokio::test]
async fn child_first_response_parent_abort_keeps_child_pending() {
    let workspace = tempfile::tempdir().unwrap();
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let started = Arc::new(tokio::sync::Notify::new());
    let signal = started.clone();
    let (dropped_tx, dropped_rx) = oneshot::channel();
    let dropped = Arc::new(std::sync::Mutex::new(Some(dropped_tx)));
    let tool = build_persistent_tool(parent.id.clone(), directory.clone(), move |_| {
        let signal = signal.clone();
        let dropped = dropped.clone();
        Box::pin(async move {
            let _drop = DropSignal(dropped.lock().unwrap().take());
            signal.notify_one();
            std::future::pending().await
        })
    });
    let abort = tokio_util::sync::CancellationToken::new();
    let context = Arc::new(
        ToolUseContext::new(&parent.id, Some(directory.clone())).with_abort_token(abort.clone()),
    );
    let launched = scope_tool_use_context(
        context,
        tool.execute(json!({"action":"launch", "agent":"writer", "prompt":"background abort"})),
    )
    .await
    .unwrap();
    assert!(launched.success);
    tokio::time::timeout(Duration::from_secs(10), started.notified()).await.unwrap();
    abort.cancel();
    tokio::time::timeout(Duration::from_secs(10), dropped_rx).await.unwrap().unwrap();
    let waited = tool.execute(json!({"action":"wait", "timeout_ms":10000})).await.unwrap();
    let body: Value = serde_json::from_str(&waited.output).unwrap();
    assert_eq!(body["tasks"][0]["state"], "cancelled");
    assert_child_publication(
        &directory,
        body["tasks"][0]["child_session_id"].as_str().unwrap(),
        false,
    )
    .await;
}

#[tokio::test]
async fn child_first_response_followup_publishes_failed_launch_on_same_id() {
    let tenant = vw_api_transport::TenantScope::new("test-platform", "agent-tool").unwrap();
    let workspace = tempfile::tempdir().unwrap();
    crate::project::from_directory(&tenant, workspace.path()).await.unwrap();
    crate::session::ui_store::with_tenant_scope(tenant, async {
        let directory = workspace.path().to_string_lossy().to_string();
        let parent = create_parent(directory.clone()).await;
        let count = Arc::new(AtomicUsize::new(0));
        let observed = count.clone();
        let second_started = Arc::new(tokio::sync::Notify::new());
        let notify = second_started.clone();
        let tool =
            Arc::new(build_persistent_tool(parent.id.clone(), directory.clone(), move |request| {
                let observed = observed.clone();
                let notify = notify.clone();
                Box::pin(async move {
                    let turn = observed.fetch_add(1, Ordering::SeqCst) + 1;
                    assert_eq!(request.model.as_deref(), Some("test-provider/test-model"));
                    assert_eq!(request.allowed_tools, Some(Vec::new()));
                    if turn == 1 {
                        return Err(crate::gateway::ApiError::internal("first request failed"));
                    }
                    assert_eq!(
                        request.messages.last().unwrap()["content"],
                        format!("attempt {turn}")
                    );
                    notify.notify_one();
                    Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                        output: format!("result {turn}"),
                        message_id: None,
                        parent_message_id: None,
                    })
                })
            }));
        let context = Arc::new(
            ToolUseContext::new(&parent.id, Some(directory.clone()))
                .with_provider("test-provider")
                .with_model("test-model"),
        );
        let launched = scope_tool_use_context(
            context.clone(),
            tool.execute(json!({"action":"launch","agent":"writer","prompt":"first"})),
        )
        .await
        .unwrap();
        let body: Value = serde_json::from_str(&launched.output).unwrap();
        let child = body["child_session_id"].as_str().unwrap().to_string();
        let first = tool
            .coordinator()
            .wait(
                &parent.id,
                std::slice::from_ref(&child),
                WaitCondition::All,
                Duration::from_secs(10),
            )
            .await
            .unwrap();
        assert_eq!(
            first.tasks[0].state,
            crate::session::child_agent::coordinator::ChildAgentTaskState::Failed
        );
        assert_child_publication(&directory, &child, false).await;
        let followup_tool = tool.clone();
        let followup_child = child.clone();
        let followed = crate::project::instance::provide(directory.clone(), None, move || {
            Box::pin(async move {
                scope_tool_use_context(
                context,
                followup_tool.execute(
                    json!({"action":"followup_task","target":followup_child,"message":"attempt 2"}),
                ),
            )
            .await
            })
        })
        .await
        .unwrap()
        .unwrap();
        assert!(followed.success);
        tokio::time::timeout(Duration::from_secs(10), second_started.notified()).await.unwrap();
        let outcome = tool
            .coordinator()
            .wait(
                &parent.id,
                std::slice::from_ref(&child),
                WaitCondition::All,
                Duration::from_secs(10),
            )
            .await
            .unwrap();
        assert!(!outcome.timed_out);
        assert_eq!(outcome.tasks[0].turn, 2);
        assert_eq!(outcome.tasks[0].output.as_deref(), Some("result 2"));
        assert_eq!(count.load(Ordering::SeqCst), 2);
        assert_child_publication(&directory, &child, true).await;
        let published = load_session(directory, child.clone()).await;
        assert_eq!(published.title, "attempt 2");
        assert!(
            crate::session::ui_store::load_agent_session_scoped_for_tenant(
                &vw_api_transport::TenantScope::default(),
                &child,
                Some(&published.project_id),
            )
            .is_none()
        );
        tool.coordinator().cancel(&parent.id, &child).unwrap();
    })
    .await;
}

#[tokio::test]
async fn child_first_response_nested_publication_leaves_parent_pending() {
    let workspace = tempfile::tempdir().unwrap();
    let directory = workspace.path().to_string_lossy().to_string();
    let root = create_parent(directory.clone()).await;
    let coordinator = ChildAgentCoordinator::new(8);
    let nested_coordinator = coordinator.clone();
    let nested_directory = directory.clone();
    let tool = build_persistent_tool(root.id.clone(), directory.clone(), move |request| {
        let directory = nested_directory.clone();
        let coordinator = nested_coordinator.clone();
        Box::pin(async move {
            let parent = request.session_id.unwrap().0;
            let nested = build_persistent_tool(parent.clone(), directory.clone(), |_| {
                Box::pin(async {
                    Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                        output: "nested result".into(),
                        message_id: None,
                        parent_message_id: None,
                    })
                })
            })
            .with_coordinator(coordinator);
            let result = nested
                .execute(json!({"action":"run","agent":"writer","prompt":"nested task"}))
                .await
                .unwrap();
            assert!(result.success);
            let result: Value = serde_json::from_str(&result.output).unwrap();
            let child = result["child_session_id"].as_str().unwrap();
            assert_child_publication(&directory, child, true).await;
            let child = load_session(directory.clone(), child.into()).await;
            assert_eq!(child.parent_id.as_deref(), Some(parent.as_str()));
            assert_eq!(child.title, "nested task");
            assert_child_publication(&directory, &parent, false).await;
            Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                output: "parent result".into(),
                message_id: None,
                parent_message_id: None,
            })
        })
    })
    .with_coordinator(coordinator);
    let result = tool
        .execute(json!({"action":"run","agent":"writer","prompt":"parent task"}))
        .await
        .unwrap();
    assert!(result.success);
    let result: Value = serde_json::from_str(&result.output).unwrap();
    let parent = result["child_session_id"].as_str().unwrap();
    assert_child_publication(&directory, parent, true).await;
    assert_eq!(load_session(directory.clone(), parent.into()).await.title, "parent task");
    assert_eq!(load_session(directory.clone(), root.id.clone()).await.title, root.title);

    let fork = crate::project::instance::provide(directory, None, move || {
        Box::pin(async move { crate::session::session::fork(&root.id, None).await })
    })
    .await
    .unwrap()
    .unwrap();
    assert!(!fork.is_agent_tool());
    assert!(!fork.is_first_response_pending());
}

use session_port::child_agent::{ChildAgentTerminalState, ForkTurns};
use tool_agents::agent_tool::{ChildToolPolicy, ChildToolScope, ChildTurnRequest};

fn collab_request(agent: &str) -> ChildTurnRequest<'_> {
    ChildTurnRequest { agent, prompt: "inspect", context: None, fork_turns: ForkTurns::None }
}

#[tokio::test]
async fn collab_04_host_and_run_share_model_and_narrow_only_host_tools() {
    let workspace = tempfile::tempdir().unwrap();
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let role = DelegateAgentConfig {
        provider: "token-plan".into(),
        model: "qwen3.7-plus".into(),
        allowed_tools: vec!["file_read".into(), "file_write".into()],
        ..Default::default()
    };
    let agents = HashMap::from([
        ("writer".into(), role.clone()),
        ("fixed".into(), DelegateAgentConfig { force_model_selection: true, ..role }),
    ]);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let tool = AgentTool::new(agents, Some(parent.id.clone()), directory.clone().into())
        .with_child_agent_stream_executor(Arc::new(move |request| {
            assert_eq!(
                request.options.as_ref().unwrap()["delegate_trusted_user_selected_skills"],
                json!(["trusted"])
            );
            tx.send((request.model, request.allowed_tools)).unwrap();
            Box::pin(async {
                Ok(crate::gateway::api::handlers::session::stream::GatewayChatStreamCollected {
                    output: "report".into(),
                    message_id: None,
                    parent_message_id: None,
                })
            })
        }));
    let context = ToolUseContext::new(&parent.id, Some(directory))
        .with_agent_name("main")
        .with_provider("parent")
        .with_model("model")
        .with_trusted_user_selected_skills(["trusted"]);
    scope_tool_use_context(Arc::new(context), async {
        assert!(
            tool.execute(
                json!({"action":"run","agent":"writer","prompt":"inspect","fork_turns":"none"})
            )
            .await
            .unwrap()
            .success
        );
        assert_eq!(
            rx.recv().await.unwrap(),
            (Some("parent/model".into()), Some(vec!["file_read".into(), "file_write".into()]))
        );
        for (agent, tools, model, expected) in [
            ("writer", None, "parent/model", vec!["file_read".to_string()]),
            ("fixed", Some(&[] as &[String]), "token-plan/qwen3.7-plus", vec![]),
        ] {
            let running = tool
                .start_controlled_turn(
                    collab_request(agent),
                    ChildToolScope { policy: ChildToolPolicy::ReadOnly, tools },
                )
                .await
                .unwrap();
            let id = running.child_session_id().to_owned();
            let result = running.wait().await.unwrap();
            assert_eq!(result.child_session_id, id);
            assert_eq!(result.terminal_state, ChildAgentTerminalState::Succeeded);
            assert_eq!(result.output.as_deref(), Some("report"));
            assert_eq!(rx.recv().await.unwrap(), (Some(model.into()), Some(expected)));
        }
    })
    .await;
}

#[tokio::test]
async fn collab_04_depth_and_ancestor_rejection_create_no_children() {
    let workspace = tempfile::tempdir().unwrap();
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let coordinator = ChildAgentCoordinator::new(8);
    let created = Arc::new(AtomicUsize::new(0));
    let count = created.clone();
    let tool = AgentTool::new(
        HashMap::from([(
            "writer".into(),
            DelegateAgentConfig { max_depth: 0, ..Default::default() },
        )]),
        Some(parent.id.clone()),
        directory.clone().into(),
    )
    .with_coordinator(coordinator.clone())
    .with_child_session_created_callback(Arc::new(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
    }));
    let context = ToolUseContext::new(&parent.id, Some(directory)).with_agent_name("main");
    scope_tool_use_context(Arc::new(context), async {
        for reason in ["depth limit", "matches ancestor"] {
            let result = tool
                .start_controlled_turn(collab_request("writer"), ChildToolScope::default())
                .await;
            assert!(result.err().unwrap().to_string().contains(reason));
            if reason == "depth limit" {
                coordinator.register("root", &parent.id, "writer", "inspect").unwrap();
            }
        }
    })
    .await;
    assert_eq!(created.load(Ordering::SeqCst), 0);
    assert!(coordinator.snapshots(&parent.id, &[]).unwrap().is_empty());
}

#[tokio::test]
async fn collab_04_cancel_and_drop_return_the_only_permit() {
    let workspace = tempfile::tempdir().unwrap();
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let coordinator = ChildAgentCoordinator::new(8);
    let tool = build_persistent_tool(parent.id.clone(), directory.clone(), move |_| {
        tx.send(()).unwrap();
        Box::pin(std::future::pending())
    })
    .with_max_parallel_subagents(1)
    .with_coordinator(coordinator.clone());
    let context = ToolUseContext::new(&parent.id, Some(directory)).with_agent_name("main");
    scope_tool_use_context(Arc::new(context), async {
        for abandon in [true, false] {
            let running = tokio::time::timeout(
                Duration::from_secs(5),
                tool.start_controlled_turn(collab_request("writer"), ChildToolScope::default()),
            )
            .await
            .unwrap()
            .unwrap();
            tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.unwrap().unwrap();
            let child = running.child_session_id().to_owned();
            if abandon {
                drop(running);
            } else {
                running.cancel();
                assert_eq!(
                    running.wait().await.unwrap().terminal_state,
                    ChildAgentTerminalState::Cancelled
                );
            }
            tokio::time::timeout(Duration::from_secs(5), async {
                while !coordinator
                    .snapshot(&parent.id, &child)
                    .is_some_and(|task| task.state.is_terminal())
                {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            assert!(
                coordinator.close_descendant_runtimes(&parent.id, Duration::from_secs(5)).await
            );
        }
    })
    .await;
}

#[tokio::test]
async fn collab_04_stream_failure_releases_capacity_and_closes_followup() {
    let workspace = tempfile::tempdir().unwrap();
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let coordinator = ChildAgentCoordinator::new(8);
    let tool = build_persistent_tool(parent.id.clone(), directory.clone(), |_| {
        Box::pin(async { Err(crate::gateway::ApiError::internal("provider unavailable")) })
    })
    .with_max_parallel_subagents(1)
    .with_coordinator(coordinator.clone());
    let context = ToolUseContext::new(&parent.id, Some(directory)).with_agent_name("main");
    scope_tool_use_context(Arc::new(context), async {
        for _ in 0..2 {
            let running = tokio::time::timeout(
                Duration::from_secs(5),
                tool.start_controlled_turn(collab_request("writer"), ChildToolScope::default()),
            )
            .await
            .unwrap()
            .unwrap();
            let result = running.wait().await.unwrap();
            assert_eq!(result.terminal_state, ChildAgentTerminalState::Failed);
            assert!(result.error.is_some());
            assert!(
                tool.coordinator()
                    .followup_task(&parent.id, &result.child_session_id, "retry".into())
                    .is_err()
            );
        }
    })
    .await;
}

#[tokio::test]
async fn collab_04_creation_failure_returns_permit_without_reporting_child() {
    let workspace = tempfile::tempdir().unwrap();
    let directory = workspace.path().to_string_lossy().to_string();
    let parent = create_parent(directory.clone()).await;
    let created = Arc::new(AtomicUsize::new(0));
    let count = created.clone();
    let tool = build_persistent_tool(parent.id.clone(), directory.clone(), |_| {
        panic!("unexpected stream")
    })
    .with_max_parallel_subagents(1)
    .with_child_session_created_callback(Arc::new(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
    }));
    let context =
        ToolUseContext::new(&parent.id, Some(format!("{directory}/other"))).with_agent_name("main");
    for _ in 0..2 {
        let result = tokio::time::timeout(
            Duration::from_secs(5),
            scope_tool_use_context(
                Arc::new(context.clone()),
                tool.start_controlled_turn(collab_request("writer"), ChildToolScope::default()),
            ),
        )
        .await
        .unwrap();
        assert!(result.err().unwrap().to_string().contains("workspace mismatch"));
    }
    assert_eq!(created.load(Ordering::SeqCst), 0);
}

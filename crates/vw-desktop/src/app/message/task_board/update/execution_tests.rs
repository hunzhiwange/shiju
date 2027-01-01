#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("execution_tests"));
}

fn task_board_handoff_fixture() -> serde_json::Value {
    serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../libs/api-agent-scheduler/tests/fixtures/task_board_handoff.json"
    )))
    .unwrap()
}

static RECORDING_GATEWAY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn task_pool_desktop_non_git_can_start_and_retry() {
    let _guard = RECORDING_GATEWAY.lock().await;
    use iced_runtime::futures::futures::StreamExt;
    let gateway = DesktopRecordingGateway::start();
    let directory = tempfile::tempdir().unwrap();
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.project_path = Some(directory.path().to_string_lossy().into_owned());
    app.workspace_state.project_is_git_repo = false;
    async fn change_dispatch(app: &mut crate::app::App, enabled: bool) {
        use iced_runtime::futures::futures::StreamExt;
        use super::TaskBoardMessage;

        let message = if enabled { TaskBoardMessage::StartExecution } else { TaskBoardMessage::StopExecution };
        let task = super::update(app, message);
        let mut stream = iced_runtime::task::into_stream(task).unwrap();
        let response = tokio::time::timeout(std::time::Duration::from_secs(10), stream.next())
            .await
            .unwrap();
        let Some(iced_runtime::Action::Output(crate::app::Message::TaskBoard(response))) = response else {
            panic!("expected global scheduler status");
        };
        assert!(matches!(
            response.as_ref(),
            TaskBoardMessage::SchedulerDispatchLoaded { result: Ok(actual), .. }
                if *actual == enabled
        ));
        let _ = super::update(app, *response);
        assert_eq!(app.task_board.scheduler_dispatch_enabled, Some(enabled));
    }
    change_dispatch(&mut app, false).await;
    for status in [crate::app::task::TaskStatus::Pending, crate::app::task::TaskStatus::Failed] {
        let mut task = crate::app::task::Task::new(1);
        task.status = status;
        task.id = "desktop-task".into();
        app.task_board.task_board_tasks = vec![task];
        let command = super::update(
            &mut app,
            super::TaskBoardMessage::ExecuteTask { task_id: "desktop-task".into() },
        );
        let mut stream = iced_runtime::task::into_stream(command).unwrap();
        let result =
            tokio::time::timeout(std::time::Duration::from_secs(10), stream.next()).await.unwrap();
        match result {
            Some(iced_runtime::Action::Output(crate::app::Message::TaskBoard(board))) => {
                match *board {
                    super::TaskBoardMessage::AgentSchedulerStatusLoaded { result, .. } => {
                        result.expect("scheduler response must deserialize");
                    }
                    _ => panic!("expected scheduler status output"),
                }
            }
            _ => panic!("expected scheduler status output"),
        }
    }
    change_dispatch(&mut app, true).await;
    app.task_board.task_board_settings.max_concurrent = 7;
    let tick = super::update(&mut app, super::TaskBoardMessage::ExecutionTick);
    let mut stream = iced_runtime::task::into_stream(tick).unwrap();
    for _ in 0..2 {
        tokio::time::timeout(std::time::Duration::from_secs(10), stream.next()).await.unwrap();
    }
    let requests = gateway.finish();
    let updates: Vec<_> = requests.iter().filter_map(|(path, body)| {
        (path == "/v1/global/config").then(|| body["scheduler"]["enabled"].as_bool()).flatten()
    }).collect();
    assert_eq!(updates, vec![false, true]);
    assert!(
        requests
            .iter()
            .any(|(_, body)| body.get("desired_capacity") == Some(&serde_json::json!(7)))
    );
    let commands: Vec<_> =
        requests.iter().filter(|(_, body)| body.get("command").is_some()).collect();
    assert_eq!(commands.len(), 2);
    assert_eq!(commands[0].1["command"], "start");
    assert_eq!(commands[1].1["command"], "retry");
    assert!(requests.iter().all(|(path, _)| !path.contains("/git/")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn task_board_handoff_e2e_posts_drafts_and_confirms_business_fields_only() {
    use super::TaskBoardMessage;
    use crate::app::{App, Message};
    use desktop_task_board::creation::{AiAgent, AiDirectory, AiEvent, AiState, Event};
    use iced_runtime::futures::futures::StreamExt;
    use serde_json::json;

    async fn complete(task: iced::Task<Message>) -> TaskBoardMessage {
        let mut stream = iced_runtime::task::into_stream(task).unwrap();
        let result = tokio::time::timeout(std::time::Duration::from_secs(10), stream.next())
            .await
            .expect("gateway response timeout");
        match result {
            Some(iced_runtime::Action::Output(Message::TaskBoard(message))) => *message,
            _ => panic!("expected task board response"),
        }
    }

    let _guard = RECORDING_GATEWAY.lock().await;
    let gateway = DesktopRecordingGateway::start();
    let (mut app, _) = App::new();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().display().to_string();
    app.navigation_tabs.project_path = Some(path.clone());
    app.task_board.task_board_create_modal_open = true;
    app.task_board.task_board_close_after_create = false;
    app.task_board.create.project_path = Some(path);
    app.task_board.create.settings = Some(Default::default());
    app.task_board.task_board_draft.description = "Manual creation".into();
    app.task_board.task_board_draft.assignee = "fixture-member".into();
    let manual = complete(super::super::update(&mut app, TaskBoardMessage::CreateTaskSubmitted)).await;
    assert!(matches!(manual, TaskBoardMessage::Creation(Event::Submitted { result: Ok(_), .. })));
    let _ = super::super::update(&mut app, manual);

    let agent = AiAgent { id: "main".into(), label: "Fixture agent".into() };
    let ai_message = |event| TaskBoardMessage::Creation(Event::Ai(event));
    for plan in [false, true] {
        app.task_board.create.candidates_loading = false;
        app.task_board.task_board_draft.description = "Draft me".into();
        app.task_board.task_board_draft.prompt = "Include tests".into();
        app.task_board.task_board_draft.label_ids = Some(vec!["fixture-label".into()]);
        app.task_board.create.ai = Some(AiState {
            use_plan_skill: plan,
            directory: Some(AiDirectory {
                agents: vec![agent.clone()],
                selected: agent.clone(),
                default_model: None,
                acp_backend: None,
                acp_sources: None,
                models: Some(Vec::new()),
            }),
            ..Default::default()
        });
        let generated = complete(super::super::update(&mut app, ai_message(AiEvent::Generate))).await;
        assert!(matches!(
            generated,
            TaskBoardMessage::Creation(Event::Ai(AiEvent::DraftGenerated { result: Ok(_), .. }))
        ));
        let _ = super::super::update(&mut app, generated);
        let edited = if plan { "Edited plan" } else { "Edited task" };
        let _ = super::super::update(&mut app, ai_message(AiEvent::EditTitle(Vec::new(), edited.into())));
        let confirmation = complete(super::super::update(&mut app, ai_message(AiEvent::Confirm))).await;
        if plan {
            assert!(matches!(
                confirmation,
                TaskBoardMessage::Creation(Event::Submitted { result: Err(_), .. })
            ));
            let _ = super::super::update(&mut app, confirmation);
            let retried = complete(super::super::update(&mut app, ai_message(AiEvent::Confirm))).await;
            assert!(matches!(
                retried,
                TaskBoardMessage::Creation(Event::Submitted { result: Ok(_), .. })
            ));
            let _ = super::super::update(&mut app, retried);
        } else {
            assert!(matches!(
                confirmation,
                TaskBoardMessage::Creation(Event::Submitted { result: Ok(_), .. })
            ));
            let _ = super::super::update(&mut app, confirmation);
        }
    }

    let requests = gateway.finish();
    let drafts: Vec<_> =
        requests.iter().filter(|(path, _)| path.ends_with("/tasks/draft")).collect();
    assert_eq!(drafts.len(), 2);
    let fixture = task_board_handoff_fixture();
    let mut plain_request = fixture["request"].clone();
    plain_request["use_plan_skill"] = json!(false);
    assert_eq!(drafts[0].1, plain_request);
    assert_eq!(drafts[1].1, fixture["request"]);
    let singles: Vec<_> = requests.iter().filter(|(path, _)| path.ends_with("/tasks")).collect();
    assert_eq!(singles.len(), 2);
    assert_eq!(singles[0].1["title"], "Manual creation");
    assert_eq!(singles[1].1["title"], "Edited task");
    assert_eq!(singles[1].1["metadata"]["prompt"], "Generated work");
    let trees: Vec<_> = requests.iter().filter(|(path, _)| path.ends_with("/tasks/tree")).collect();
    assert_eq!(trees.len(), 2);
    assert_eq!(trees[0], trees[1]);
    let tree = &trees[0].1;
    assert_eq!(tree["project_id"], "project-test");
    let mut edited = fixture["preview"].clone();
    edited["title"] = fixture["edited_title"].clone();
    assert_eq!(tree["draft"], edited);
    assert_eq!(tree["label_ids"], json!([fixture["label_id"]]));
    for body in [&singles[1].1, tree] {
        for key in ["agent_id", "model_source", "model", "reasoning_effort", "use_plan_skill"] {
            assert!(body.get(key).is_none());
            assert!(body["metadata"].get(key).is_none());
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn task_board_handoff_e2e_saves_and_reopens_project_step() {
    use crate::app::{App, Message, Screen, views::workflow_manager};
    use desktop_task_model::workflow::{default_task_workflow, task_workflow_snapshot_for_gateway};
    use desktop_workflow_ui::workflow_manager::{
        HandoffComposerAction, HandoffTarget, ProjectWorkflowDrawerEvent as Drawer,
        WorkflowManagerMessage as Event,
    };
    use iced_runtime::futures::futures::StreamExt;
    use serde_json::json;

    async fn save(app: &mut App) {
        let command = workflow_manager::update_app(app, Event::ProjectDrawer(Drawer::SaveHandoff));
        let mut stream = iced_runtime::task::into_stream(command).expect("workflow save command");
        let applied = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(Message::WorkflowManager(manager)) = action
                    && let event @ Event::ProjectWorkflowApplied { .. } = *manager
                {
                    return event;
                }
            }
            panic!("expected workflow save response");
        })
        .await
        .expect("workflow save timeout");
        assert!(matches!(&applied, Event::ProjectWorkflowApplied { result: Ok(Some(_)), .. }));
        let _ = workflow_manager::update_app(app, applied);
    }

    let _guard = RECORDING_GATEWAY.lock().await;
    let gateway = DesktopRecordingGateway::start();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().display().to_string();
    let (mut app, _) = App::new();
    app.navigation_tabs.screen = Screen::WorkflowManager;
    app.navigation_tabs.project_path = Some(path.clone());
    let snapshot = task_workflow_snapshot_for_gateway(&default_task_workflow().into());
    let generation = app.workflow_manager.begin_project_workflow_load(&path).unwrap();
    let _ = workflow_manager::update_app(
        &mut app,
        Event::ProjectWorkflowLoaded {
            path: path.clone(),
            generation,
            result: Ok(Some(snapshot.clone())),
        },
    );
    let open = |app: &mut App| {
        let _ = workflow_manager::update_app(
            app,
            Event::ProjectDrawer(Drawer::OpenStageModal {
                path: path.clone(),
                status_key: "running".into(),
            }),
        );
        assert_eq!(app.workflow_manager.project_handoff_modal_path(), Some(path.as_str()));
    };
    let contract = task_board_handoff_fixture();
    let handoff = serde_json::from_value(contract["handoff"].clone()).unwrap();
    open(&mut app);
    let _ = workflow_manager::update_app(
        &mut app,
        Event::ProjectDrawer(Drawer::ChangeHandoff(handoff)),
    );
    save(&mut app).await;
    assert!(app.workflow_manager.project_handoff_modal_path().is_none());

    let toggle = |app: &mut App| {
        let _ = workflow_manager::update_app(
            app,
            Event::HandoffComposer {
                target: HandoffTarget::Project,
                action: HandoffComposerAction::Workflow(false),
            },
        );
    };
    open(&mut app);
    toggle(&mut app);
    let _ = workflow_manager::update_app(&mut app, Event::ProjectDrawer(Drawer::Close));
    open(&mut app);
    assert!(
        app.workflow_manager.begin_project_handoff_edit(&path).is_none(),
        "cancelled handoff edit must not be saved on reopening",
    );
    toggle(&mut app);
    save(&mut app).await;

    let requests = gateway.finish();
    let saves: Vec<_> = requests.iter().filter(|(path, _)| path.ends_with("/workflow")).collect();
    assert_eq!(saves.len(), 2);
    assert_eq!(
        saves[0].1,
        json!({"status_key": "running", "expected_workflow": snapshot, "handoff": contract["handoff"]}),
    );
    let mut edited = contract["handoff"].clone();
    edited["execution"].as_object_mut().unwrap().remove("workflow_enabled");
    assert_eq!(saves[1].1["handoff"], edited);
    let running = saves[1].1["expected_workflow"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|step| step["status_key"] == "running")
        .unwrap();
    assert_eq!(running["handoff"], contract["handoff"]);
}

struct DesktopRecordingGateway {
    _directory: tempfile::TempDir,
    previous: Option<std::ffi::OsString>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<Vec<(String, serde_json::Value)>>>,
}

impl DesktopRecordingGateway {
    fn start() -> Self {
        use config_ui::{GatewayClientServerConfig, GatewayClientSystemSettingsConfig};
        let directory = tempfile::tempdir().unwrap();
        let previous = std::env::var_os("VIBEWINDOW_CONFIG_DIR");
        unsafe {
            std::env::set_var("VIBEWINDOW_CONFIG_DIR", directory.path());
        }
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut config = GatewayClientSystemSettingsConfig::default();
        config.set_servers(
            vec![GatewayClientServerConfig {
                id: "test".into(),
                name: "test".into(),
                host: "127.0.0.1".into(),
                port: listener.local_addr().unwrap().port(),
                bearer_token: "test-token".into(),
                ..Default::default()
            }],
            "test".into(),
        );
        std::fs::write(
            directory.path().join("gateway-client-bootstrap.json"),
            serde_json::to_vec(&config).unwrap(),
        )
        .unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done = stop.clone();
        let handle = std::thread::spawn(move || {
            use serde_json::json;
            use std::io::{Read, Write};
            let mut requests: Vec<(String, serde_json::Value)> = Vec::new();
            let mut scheduler_enabled = true;
            while !done.load(std::sync::atomic::Ordering::SeqCst) {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
                let mut bytes = Vec::new();
                let mut buffer = [0; 4096];
                let (headers, body) = loop {
                    let n = stream.read(&mut buffer).unwrap();
                    assert!(n > 0);
                    bytes.extend_from_slice(&buffer[..n]);
                    if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&bytes[..end]).to_string();
                        let length = headers
                            .lines()
                            .find_map(|line| {
                                let (key, value) = line.split_once(':')?;
                                key.eq_ignore_ascii_case("content-length")
                                    .then(|| value.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if bytes.len() >= end + 4 + length {
                            break (
                                headers,
                                serde_json::from_slice::<serde_json::Value>(
                                    &bytes[end + 4..end + 4 + length],
                                )
                                .unwrap_or(json!({})),
                            );
                        }
                    }
                };
                let path =
                    headers.lines().next().unwrap().split_whitespace().nth(1).unwrap().to_string();
                let mut status = "200 OK";
                let response = if path == "/v1/global/config" {
                    if let Some(enabled) = body["scheduler"]["enabled"].as_bool() {
                        scheduler_enabled = enabled;
                        serde_json::Value::Null
                    } else {
                        json!({"scheduler": {"enabled": scheduler_enabled}})
                    }
                } else if path.ends_with("/tasks/draft") {
                    let mut preview = task_board_handoff_fixture()["preview"].clone();
                    if body["use_plan_skill"] != true {
                        preview["children"] = json!([]);
                    }
                    preview
                } else if path.ends_with("/tasks/tree") {
                    if requests.iter().any(|(previous, _)| previous == &path) {
                        json!({"root_task_id":"desktop-task","tasks":[{"id":"desktop-task","title":body["draft"]["title"],"kind":"finite","status":"queued","created_at_ms":1,"updated_at_ms":1}]})
                    } else {
                        status = "400 Bad Request";
                        json!({"message":"Fixture confirmation error"})
                    }
                } else if path.ends_with("/workflow") && body.get("handoff").is_some() {
                    let mut workflow = body["expected_workflow"].clone();
                    let step = workflow["steps"]
                        .as_array_mut()
                        .unwrap()
                        .iter_mut()
                        .find(|step| step["status_key"] == body["status_key"])
                        .unwrap();
                    step["handoff"] = body["handoff"].clone();
                    json!({"project_id": "project-test", "workflow": workflow})
                } else if path.contains("git/resolve") {
                    assert_eq!(body["create_if_missing"], false);
                    json!({"project_id":"project-test"})
                } else if path.contains("projects/resolve") {
                    json!({"project": {"id":"project-test", "name":"test", "directory":body["directory"], "display_path":"test", "status":"ready", "created_at_ms":1,"updated_at_ms":1,"git":{"is_repo":false,"has_uncommitted_changes":false}}})

                } else if body.get("desired_capacity").is_some() {
                    json!({"idle_count":7,"target_idle_count":7})
                } else if body.get("command").is_some() {
                    json!({"accepted":true})
                } else if body.get("task_id").is_some() {
                    json!({"task_id":"desktop-task", "task":{"id":"desktop-task", "title":"test", "kind":"finite", "status":"failed", "created_at_ms":1,"updated_at_ms":1}})
                } else {
                    json!({"project_id":"project-test","tasks":[]})
                };
                requests.push((path, body));
                let response = response.to_string();
                write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", response.len(), response).unwrap();
            }
            requests
        });
        Self { _directory: directory, previous, stop, handle: Some(handle) }
    }
    fn finish(mut self) -> Vec<(String, serde_json::Value)> {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        self.handle.take().unwrap().join().unwrap()
    }
}
impl Drop for DesktopRecordingGateway {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        match self.previous.take() {
            Some(value) => unsafe { std::env::set_var("VIBEWINDOW_CONFIG_DIR", value) },
            None => unsafe { std::env::remove_var("VIBEWINDOW_CONFIG_DIR") },
        }
    }
}

#[test]
fn task_pool_switching_employee_view_preserves_capacity() {
    let project = tempfile::tempdir().unwrap();
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.project_path = Some(project.path().display().to_string());
    app.task_board.task_board_worktree_desired_capacity = Some(17);
    for pixel in [false, true] {
        let _ = crate::app::message::task_board::update(
            &mut app,
            super::TaskBoardMessage::ToggleWorktreePixelOffice(pixel),
        );
        assert_eq!(app.task_board.task_board_worktree_pixel_office, pixel);
        assert_eq!(app.task_board.task_board_worktree_desired_capacity, Some(17));
    }
    assert!(!project.path().join(".git").exists());
    assert_eq!(std::fs::read_dir(project.path()).unwrap().count(), 0);
}

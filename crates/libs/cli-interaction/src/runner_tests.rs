use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use vw_api_agent_scheduler::AgentSchedulerScopeDto;
use vw_api_transport::id::ProjectId;
use vw_gateway_client::{GatewayClient, GatewayEndpoint};
use gateway_cron::{CronJobDto};
use vw_tui::V3Action;

use super::app::{
    ActiveRunner, STREAM_EVENT_BUDGET, TERMINAL_EVENT_BUDGET, V3GatewayApp,
    apply_ready_terminal_events, initial_tui_state,
};
use super::commands::{
    SCHEDULE_SELECTION_SURFACE, TASK_SELECTION_SURFACE, WORKSPACE_FILES_SURFACE,
};
use cli_interaction_model::background_task::{
    BackgroundTask, BackgroundTaskKind, BackgroundTaskPanel, BackgroundTaskStatus,
    CanonicalTaskStatus,
};
use cli_interaction_model::schedule_panel::{SchedulePanel, SchedulePanelItem};
use cli_interaction_model::workflow_panel::{WorkflowPanel, WorkflowPanelItem};
use cli_interaction_model::snapshots::CronJobSnapshot;
use cli_gateway_transport::gateway::{GatewaySessionSeed, GatewayUiRuntime};
use cli_interaction_state::TuiState;

#[test]
fn active_runner_drain_yields_after_stream_budget() {
    let mut app = test_app(GatewayEndpoint::new("127.0.0.1", 9));
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));
    runner.install_test_stream(
        (0..=STREAM_EVENT_BUDGET)
            .map(|_| vw_gateway_client::GatewayChatStreamEvent::Delta("x".to_string())),
    );

    assert!(runner.drain(&mut app), "a full stream budget must yield remaining work");
    let rendered =
        app.transcript_lines(80, true).iter().map(ToString::to_string).collect::<String>();
    assert_eq!(rendered.matches('x').count(), STREAM_EVENT_BUDGET);

    runner.drain(&mut app);
    let rendered =
        app.transcript_lines(80, true).iter().map(ToString::to_string).collect::<String>();
    assert_eq!(rendered.matches('x').count(), STREAM_EVENT_BUDGET + 1);
}

#[test]
fn ready_key_burst_is_applied_before_next_frame() {
    let mut app = test_app(GatewayEndpoint::new("127.0.0.1", 9));
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));
    let mut events = (0..TERMINAL_EVENT_BUDGET)
        .map(|_| Event::Key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE)))
        .chain(std::iter::once(Event::Key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::NONE))));
    let first = events.next().expect("non-empty input burst");

    let outcome = apply_ready_terminal_events(&mut app, &mut runner, first, || Ok(events.next()))
        .expect("apply ready terminal events");

    assert_eq!(outcome.processed, TERMINAL_EVENT_BUDGET);
    app.widget_mut().flush_paste_burst_if_due(Instant::now() + Duration::from_secs(1));
    assert_eq!(app.widget().draft(), "a".repeat(TERMINAL_EVENT_BUDGET));
}

#[test]
fn active_runner_executes_local_actions_and_drains_queue() {
    let (endpoint, requests, server) = two_turn_gateway_fixture();
    let mut app = test_app(endpoint);
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|draft| {
        Ok(Some(format!("{draft} edited").trim().to_string()))
    }));

    app.widget_mut().replace_draft("draft");
    runner.execute_action(&mut app, V3Action::OpenExternalEditor);
    drain_until(&mut runner, &mut app, |runner, _| !runner.editor_in_flight());
    assert_eq!(app.widget().draft(), "draft edited");

    runner.execute_action(&mut app, V3Action::ShowTranscript);
    assert!(runner.has_transcript_pager());

    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "first".to_string(), attachments: Vec::new() },
    );
    runner.execute_action(
        &mut app,
        V3Action::Queue { text: "second".to_string(), attachments: Vec::new() },
    );
    assert_eq!(app.widget().queued_input_count(), 1);

    drain_until(&mut runner, &mut app, |runner, app| {
        !runner.has_active_stream() && app.widget().queued_input_count() == 0
    });

    let paths = requests.try_iter().collect::<Vec<_>>();
    assert_eq!(
        paths
            .iter()
            .filter(|path| path.as_str() == "/v1/chat/stream?directory=%2Fworkspace")
            .count(),
        2,
        "the queued prompt must be submitted exactly once after the first terminal event"
    );
    server.join().expect("two-turn gateway fixture");
}

#[test]
fn interrupt_stops_the_matching_resumable_stream() {
    let (endpoint, requests, server) = interrupt_gateway_fixture();
    let mut app = test_app(endpoint);
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));

    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "long running".to_string(), attachments: Vec::new() },
    );
    drain_until(&mut runner, &mut app, |_, app| {
        app.transcript_lines(80, true).iter().any(|line| line.to_string().contains("working"))
    });
    let request_id =
        runner.active_request_id().expect("active stream has a stable request id").to_string();
    runner.execute_action(&mut app, V3Action::Interrupt);

    drain_until(&mut runner, &mut app, |runner, _| !runner.has_active_stream());
    let recorded = requests.recv_timeout(Duration::from_secs(2)).expect("record stream and stop");
    assert_eq!(recorded.stream_request_id, request_id);
    assert_eq!(recorded.stop_path, format!("/v1/chat/stream/{request_id}/stop"));
    server.join().expect("interrupt gateway fixture");
}

#[test]
fn file_search_discards_stale_results_and_applies_latest_query() {
    let (endpoint, requests, server) = out_of_order_file_search_fixture();
    let mut app = test_app(endpoint);
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));

    app.widget_mut().replace_draft("@old");
    runner.execute_action(
        &mut app,
        V3Action::FileSearchQueryChanged { query: Some("old".to_string()) },
    );
    app.widget_mut().replace_draft("@new");
    runner.execute_action(
        &mut app,
        V3Action::FileSearchQueryChanged { query: Some("new".to_string()) },
    );

    let recorded = requests.recv_timeout(Duration::from_secs(3)).expect("record file searches");
    assert_eq!(recorded.len(), 2);
    assert!(recorded.iter().any(|path| {
        path == "/v1/find/file?directory=%2Fworkspace&query=old&dirs=false&type=file&limit=20"
    }));
    assert!(recorded.iter().any(|path| {
        path == "/v1/find/file?directory=%2Fworkspace&query=new&dirs=false&type=file&limit=20"
    }));
    server.join().expect("out-of-order file search fixture");

    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        runner.drain(&mut app);
        let rendered = render_widget(&app);
        if rendered.contains("src/new.rs") {
            thread::sleep(Duration::from_millis(50));
            runner.drain(&mut app);
            let settled = render_widget(&app);
            assert!(settled.contains("src/new.rs"));
            assert!(!settled.contains("src/old.rs"));
            break;
        }
        assert!(Instant::now() < deadline, "latest file search result was not rendered");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn file_search_error_ends_loading_without_changing_the_draft() {
    let (endpoint, request, server) = failing_file_search_fixture();
    let mut app = test_app(endpoint);
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));

    app.widget_mut().replace_draft("@broken");
    runner.execute_action(
        &mut app,
        V3Action::FileSearchQueryChanged { query: Some("broken".to_string()) },
    );

    assert_eq!(
        request.recv_timeout(Duration::from_secs(3)).expect("record failed file search"),
        "/v1/find/file?directory=%2Fworkspace&query=broken&dirs=false&type=file&limit=20"
    );
    server.join().expect("failing file search fixture");
    drain_until(&mut runner, &mut app, |_, app| {
        render_widget(app).contains("file search unavailable")
    });
    assert_eq!(app.widget().draft(), "@broken");
}

#[test]
fn runner_renders_gateway_session_diff() {
    let (endpoint, request, server) = session_diff_fixture();
    let mut app = test_app(endpoint);
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));

    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/diff".to_string(), attachments: Vec::new() },
    );

    assert!(!runner.has_active_stream(), "/diff must not start a chat stream");
    assert_eq!(
        request.recv_timeout(Duration::from_secs(3)).expect("record session diff request"),
        "/v1/session/runner-session/diff?directory=%2Fworkspace"
    );
    server.join().expect("session diff gateway fixture");

    drain_until(&mut runner, &mut app, |_, app| {
        let rendered = render_widget(app);
        rendered.contains("src/lib.rs") && rendered.contains("new value")
    });
}

#[test]
fn runner_reports_empty_and_failed_session_diff() {
    let (endpoint, request, server) = session_diff_response_fixture("200 OK", "[]", Duration::ZERO);
    let mut app = test_app(endpoint);
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));
    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/diff".to_string(), attachments: Vec::new() },
    );
    request.recv_timeout(Duration::from_secs(3)).expect("record empty diff request");
    server.join().expect("empty diff gateway fixture");
    drain_until(&mut runner, &mut app, |_, app| {
        transcript_text(app).contains("当前会话没有文件变化")
    });

    let (endpoint, request, server) = session_diff_response_fixture(
        "503 Service Unavailable",
        r#"{"message":"diff unavailable"}"#,
        Duration::ZERO,
    );
    let mut app = test_app(endpoint);
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));
    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/diff".to_string(), attachments: Vec::new() },
    );
    request.recv_timeout(Duration::from_secs(3)).expect("record failed diff request");
    server.join().expect("failed diff gateway fixture");
    drain_until(&mut runner, &mut app, |_, app| {
        transcript_text(app).contains("failed to load session diff")
    });
}

#[test]
fn runner_reports_missing_session_id_for_diff() {
    let client =
        GatewayClient::new(GatewayEndpoint::new("127.0.0.1", 9)).expect("test gateway client");
    let runtime =
        GatewayUiRuntime::new(client, GatewaySessionSeed::new(PathBuf::from("/workspace")));
    let mut state = TuiState::default();
    state.project.workspace_root = Some(PathBuf::from("/workspace"));
    let mut app = V3GatewayApp::new(runtime, state);
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));

    runner.execute_action(
        &mut app,
        V3Action::Select { surface: "command_palette".to_string(), item_id: "diff".to_string() },
    );

    drain_until(&mut runner, &mut app, |_, app| {
        render_widget(app).contains("gateway runtime session id is required")
    });
}

#[test]
fn runner_renders_latest_doctor_result() {
    let (endpoint, requests, server) = out_of_order_doctor_fixture();
    let mut app = test_app(endpoint);
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));

    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/doctor".to_string(), attachments: Vec::new() },
    );
    assert!(!runner.has_active_stream(), "/doctor must not start a chat stream");
    assert_eq!(
        requests.recv_timeout(Duration::from_secs(3)).expect("record first doctor request"),
        "/v1/doctor"
    );

    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/doctor".to_string(), attachments: Vec::new() },
    );
    assert_eq!(
        requests.recv_timeout(Duration::from_secs(3)).expect("record second doctor request"),
        "/v1/doctor"
    );
    server.join().expect("out-of-order doctor fixture");

    drain_until(&mut runner, &mut app, |_, app| render_widget(app).contains("latest result"));
    thread::sleep(Duration::from_millis(80));
    runner.drain(&mut app);
    let rendered = render_widget(&app);
    assert!(rendered.contains("latest result"));
    assert!(!rendered.contains("stale result"));
}

#[test]
fn runner_renders_sanitized_doctor_error() {
    let (endpoint, request, server) = doctor_error_fixture();
    let mut app = test_app(endpoint);
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));

    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/doctor".to_string(), attachments: Vec::new() },
    );
    assert_eq!(
        request.recv_timeout(Duration::from_secs(3)).expect("record failed doctor request"),
        "/v1/doctor"
    );
    server.join().expect("failed doctor fixture");
    drain_until(&mut runner, &mut app, |_, app| {
        render_widget(app).contains("failed to load Gateway diagnostics")
    });
    let rendered = render_widget(&app);
    assert!(!rendered.contains("token=super-secret"));
    assert!(!rendered.contains("Bearer super-secret"));
}

#[test]
fn runner_projects_workflow_stream_and_single_terminal() {
    let (endpoint, requests, server) = workflow_gateway_fixture();
    let mut app = test_app(endpoint);
    app.state_mut().orchestration.workflows = WorkflowPanel {
        items: vec![
            WorkflowPanelItem {
                uuid: "wf/owned".to_string(),
                name: "Owned".to_string(),
                description: "Current catalog".to_string(),
            },
            WorkflowPanelItem {
                uuid: "wf/error".to_string(),
                name: "Failing".to_string(),
                description: "Current catalog".to_string(),
            },
        ],
        ..WorkflowPanel::default()
    };
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));

    runner.execute_action(
        &mut app,
        V3Action::Submit {
            text: "/workflow:wf/stale do not send".to_string(),
            attachments: Vec::new(),
        },
    );
    assert!(!runner.has_active_stream(), "stale UUID must not start a stream");
    assert!(
        requests.recv_timeout(Duration::from_millis(100)).is_err(),
        "stale UUID must add zero Gateway requests"
    );

    runner.execute_action(
        &mut app,
        V3Action::Submit {
            text: "/workflow:wf/owned deploy safely".to_string(),
            attachments: Vec::new(),
        },
    );
    assert_eq!(runner.active_stream_kind(), Some("workflow"));
    drain_until(&mut runner, &mut app, |runner, _| !runner.has_active_stream());

    let first =
        requests.recv_timeout(Duration::from_secs(3)).expect("record owned Workflow request");
    assert_eq!(first.path, "/v1/workflow/applications/wf%2Fowned/chat-messages");
    let body: serde_json::Value = serde_json::from_str(first.body.as_str()).expect("request JSON");
    assert_eq!(body["query"], "deploy safely");
    assert_eq!(body["user"], "runner-session");
    assert_eq!(body["response_mode"], "streaming");

    let ownership = runner.last_workflow_run().expect("Workflow ownership should survive terminal");
    assert_eq!(ownership.request_id(), runner.last_workflow_request_id().unwrap());
    assert_eq!(ownership.workflow_uuid(), "wf/owned");
    assert_eq!(ownership.task_id(), Some("task-1"));
    assert_eq!(ownership.workflow_run_id(), Some("run-1"));
    assert_eq!(ownership.conversation_id(), Some("conversation-1"));
    assert_eq!(ownership.pause().map(|pause| pause.node_id.as_str()), Some("approval"));
    assert_eq!(ownership.terminal_events(), 1, "workflow_finished and message_end deduplicate");

    let messages = &app.state().messages;
    assert!(messages.iter().any(|message| match message {
        cli_interaction_model::UiMessage::Progress(progress) => progress.label.contains("Prepare"),
        _ => false,
    }));
    assert!(messages.iter().any(|message| match message {
        cli_interaction_model::UiMessage::Assistant(message) => message.text.contains("deployed"),
        _ => false,
    }));
    assert!(messages.iter().any(|message| match message {
        cli_interaction_model::UiMessage::System(message) => message.text.contains("custom_progress"),
        _ => false,
    }));

    runner.execute_action(
        &mut app,
        V3Action::Submit {
            text: "/workflow:wf/error fail visibly".to_string(),
            attachments: Vec::new(),
        },
    );
    drain_until(&mut runner, &mut app, |runner, _| !runner.has_active_stream());
    let second =
        requests.recv_timeout(Duration::from_secs(3)).expect("record failing Workflow request");
    assert_eq!(second.path, "/v1/workflow/applications/wf%2Ferror/chat-messages");
    assert!(app.state().messages.iter().any(|message| match message {
        cli_interaction_model::UiMessage::Error(message) => message.message.contains("workflow exploded"),
        _ => false,
    }));
    assert_eq!(runner.last_workflow_run().unwrap().terminal_events(), 1);

    server.join().expect("workflow gateway fixture");
}

#[test]
fn runner_browses_and_reads_workspace_files_without_starting_chat() {
    let (endpoint, requests, server) = workspace_file_runner_fixture();
    let mut app = test_app(endpoint);
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));

    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/files src".to_string(), attachments: Vec::new() },
    );
    assert!(!runner.has_active_stream(), "/files must not start a chat stream");
    assert_eq!(
        requests.recv_timeout(Duration::from_secs(3)).expect("record workspace listing"),
        "/v1/file?directory=%2Fworkspace&path=src"
    );
    drain_until(&mut runner, &mut app, |_, app| render_widget(app).contains("lib.rs"));

    runner.execute_action(
        &mut app,
        V3Action::Select {
            surface: WORKSPACE_FILES_SURFACE.to_string(),
            item_id: "file:src/lib.rs".to_string(),
        },
    );
    assert_eq!(
        requests.recv_timeout(Duration::from_secs(3)).expect("record workspace read"),
        "/v1/file/read"
    );
    server.join().expect("workspace file runner fixture");
    drain_until(&mut runner, &mut app, |_, app| {
        let rendered = render_widget(app);
        rendered.contains("src/lib.rs") && rendered.contains("pub fn gateway_file")
    });
}

#[test]
fn runner_discards_stale_workspace_file_listings() {
    let (endpoint, requests, server) = out_of_order_workspace_files_fixture();
    let mut app = test_app(endpoint);
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));

    for path in ["old", "new"] {
        runner.execute_action(
            &mut app,
            V3Action::Submit { text: format!("/files {path}"), attachments: Vec::new() },
        );
    }
    let requests = requests
        .recv_timeout(Duration::from_secs(3))
        .expect("record concurrent workspace listings");
    assert_eq!(requests.len(), 2);
    server.join().expect("out-of-order workspace files fixture");

    drain_until(&mut runner, &mut app, |_, app| render_widget(app).contains("new.rs"));
    thread::sleep(Duration::from_millis(80));
    runner.drain(&mut app);
    let rendered = render_widget(&app);
    assert!(rendered.contains("new.rs"));
    assert!(!rendered.contains("old.rs"));
}

#[test]
fn runner_loads_owned_cron_history_without_cross_source_loss() {
    let (endpoint, requests, server) = cron_history_runner_fixture();
    let mut app = test_app(endpoint);
    let job = runner_cron_job("cron/owned");
    app.state_mut().orchestration.cron_jobs = vec![CronJobSnapshot::from_dto(&job)];
    app.state_mut().orchestration.schedules = SchedulePanel {
        items: vec![SchedulePanelItem {
            id: job.id.clone(),
            name: job.name.clone().expect("Cron name"),
            schedule: job.expression.clone(),
            next_run: job.next_run.clone(),
            last_status: job.last_status.clone(),
            enabled: job.enabled,
            history: Vec::new(),
            history_error: None,
        }],
        ..SchedulePanel::default()
    };
    app.state_mut().orchestration.workflows.error = Some("existing workflow warning".to_string());
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));

    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/schedule".to_string(), attachments: Vec::new() },
    );
    assert!(render_widget(&app).contains("Nightly cron/owned"));

    runner.execute_action(
        &mut app,
        V3Action::Select {
            surface: SCHEDULE_SELECTION_SURFACE.to_string(),
            item_id: "cron/stale".to_string(),
        },
    );
    drain_until(&mut runner, &mut app, |_, app| {
        transcript_text(app).contains("current Cron snapshot")
    });
    assert!(
        requests.recv_timeout(Duration::from_millis(100)).is_err(),
        "stale Cron selection must issue zero Gateway requests"
    );

    runner.execute_action(
        &mut app,
        V3Action::Select {
            surface: SCHEDULE_SELECTION_SURFACE.to_string(),
            item_id: "cron/owned".to_string(),
        },
    );
    assert_eq!(
        requests.recv_timeout(Duration::from_secs(3)).expect("record Cron runs request"),
        "/v1/cron/cron%2Fowned/runs"
    );
    server.join().expect("Cron history fixture");
    drain_until(&mut runner, &mut app, |_, app| transcript_text(app).contains("nightly complete"));
    assert_eq!(
        app.state().orchestration.workflows.error.as_deref(),
        Some("existing workflow warning"),
        "Cron source results must not replace Workflow state"
    );
}

#[test]
fn runner_loads_owned_scheduler_task_detail() {
    let (endpoint, requests, server) = task_detail_runner_fixture();
    let mut app = test_app(endpoint);
    app.state_mut().orchestration.scope = Some(
        AgentSchedulerScopeDto::for_default_tenant(ProjectId::from("project-one"))
            .expect("task scope"),
    );
    app.state_mut().orchestration.tasks = BackgroundTaskPanel {
        tasks: vec![BackgroundTask {
            id: "task/owned".to_string(),
            session_id: "project-one".to_string(),
            kind: BackgroundTaskKind::Agent,
            title: "Owned scheduler task".to_string(),
            status: BackgroundTaskStatus::Running,
            canonical_status: CanonicalTaskStatus::Running,
            detail: "Running".to_string(),
            log: Vec::new(),
        }],
        ..BackgroundTaskPanel::default()
    };
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));

    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/tasks".to_string(), attachments: Vec::new() },
    );
    assert!(render_widget(&app).contains("Owned scheduler task"));

    runner.execute_action(
        &mut app,
        V3Action::Select {
            surface: TASK_SELECTION_SURFACE.to_string(),
            item_id: "task/foreign".to_string(),
        },
    );
    drain_until(&mut runner, &mut app, |_, app| {
        transcript_text(app).contains("current project snapshot")
    });
    assert!(
        requests.recv_timeout(Duration::from_millis(100)).is_err(),
        "foreign task selection must issue zero Gateway requests"
    );

    runner.execute_action(
        &mut app,
        V3Action::Select {
            surface: TASK_SELECTION_SURFACE.to_string(),
            item_id: "task/owned".to_string(),
        },
    );
    let mut paths =
        requests.recv_timeout(Duration::from_secs(3)).expect("record task detail requests");
    paths.sort();
    assert_eq!(
        paths,
        vec![
            "/v1/agent-scheduler/projects/project-one/task-graph",
            "/v1/agent-scheduler/projects/project-one/tasks/task%2Fowned/artifacts",
            "/v1/agent-scheduler/projects/project-one/tasks/task%2Fowned/logs",
        ]
    );
    server.join().expect("task detail fixture");
    drain_until(&mut runner, &mut app, |_, app| {
        let transcript = transcript_text(app);
        transcript.contains("completed safely") && transcript.contains("report.txt")
    });
}

fn test_app(endpoint: GatewayEndpoint) -> V3GatewayApp {
    let client = GatewayClient::new(endpoint).expect("test gateway client");
    let runtime = GatewayUiRuntime::new(
        client,
        GatewaySessionSeed::new(PathBuf::from("/workspace"))
            .with_id(Some("runner-session".to_string())),
    );
    let mut state = TuiState::default();
    state.session.session_id = Some("runner-session".to_string());
    state.session.title = "Runner".to_string();
    state.project.workspace_root = Some(PathBuf::from("/workspace"));
    V3GatewayApp::new(runtime, state)
}

fn drain_until(
    runner: &mut ActiveRunner,
    app: &mut V3GatewayApp,
    complete: impl Fn(&ActiveRunner, &V3GatewayApp) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !complete(runner, app) {
        runner.drain(app);
        assert!(
            Instant::now() < deadline,
            "active runner did not settle before deadline; rendered: {}",
            render_widget(app)
        );
        thread::sleep(Duration::from_millis(10));
    }
}

fn two_turn_gateway_fixture() -> (GatewayEndpoint, mpsc::Receiver<String>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind two-turn gateway fixture");
    let port = listener.local_addr().expect("gateway fixture address").port();
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        for stream_count in 1..=2 {
            let (mut stream, _) = listener.accept().expect("accept gateway request");
            let request = read_request(&mut stream);
            sender.send(request.path.clone()).expect("record gateway request");
            if request.path == "/v1/chat/stream?directory=%2Fworkspace" {
                let body = format!(
                    "id: {stream_count}\ndata: {{\"type\":\"chat.done\",\"finish_reason\":\"stop\"}}\n\n"
                );
                write_response(&mut stream, "text/event-stream", body.as_str());
            } else {
                panic!("unexpected gateway request: {}", request.path);
            }
        }
    });
    (GatewayEndpoint::new("127.0.0.1", port), receiver, handle)
}

#[derive(Debug)]
struct InterruptRequests {
    stream_request_id: String,
    stop_path: String,
}

fn interrupt_gateway_fixture()
-> (GatewayEndpoint, mpsc::Receiver<InterruptRequests>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind interrupt gateway fixture");
    let port = listener.local_addr().expect("gateway fixture address").port();
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept stream request");
        let request = read_request(&mut stream);
        assert_eq!(request.path, "/v1/chat/stream?directory=%2Fworkspace");
        let stream_request_id = request
            .header("x-vw-stream-request-id")
            .expect("resumable stream request id")
            .to_string();
        stream
            .write_all(
                b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\nid: 1\ndata: {\"type\":\"chat.delta\",\"delta\":\"working\"}\n\n",
            )
            .expect("write streaming response");
        stream.flush().expect("flush streaming response");

        let (mut stop_stream, _) = listener.accept().expect("accept stop request");
        let stop = read_request(&mut stop_stream);
        write_response(&mut stop_stream, "application/json", r#"{"cancelled":true}"#);
        sender
            .send(InterruptRequests { stream_request_id, stop_path: stop.path })
            .expect("record stop request");
        drop(stream);
    });
    (GatewayEndpoint::new("127.0.0.1", port), receiver, handle)
}

fn out_of_order_file_search_fixture()
-> (GatewayEndpoint, mpsc::Receiver<Vec<String>>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind file search gateway fixture");
    let port = listener.local_addr().expect("gateway fixture address").port();
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        let mut requests = Vec::new();
        let mut old_stream = None;
        let mut new_stream = None;
        for _ in 0..4 {
            let (mut stream, _) = listener.accept().expect("accept file search request");
            let request = read_request(&mut stream);
            if request.path.starts_with("/v1/chat/collaboration/agents") {
                write_response(
                    &mut stream,
                    "application/json",
                    r#"{"agents":[],"modes":[],"actions":[]}"#,
                );
                continue;
            }
            if request.path.contains("query=old") {
                old_stream = Some(stream);
            } else if request.path.contains("query=new") {
                new_stream = Some(stream);
            } else {
                panic!("unexpected file search request: {}", request.path);
            }
            requests.push(request.path);
        }
        sender.send(requests).expect("record file search requests");

        write_response(
            &mut new_stream.expect("new file search request"),
            "application/json",
            r#"["src/new.rs"]"#,
        );
        thread::sleep(Duration::from_millis(100));
        write_response(
            &mut old_stream.expect("old file search request"),
            "application/json",
            r#"["src/old.rs"]"#,
        );
    });
    (GatewayEndpoint::new("127.0.0.1", port), receiver, handle)
}

fn failing_file_search_fixture() -> (GatewayEndpoint, mpsc::Receiver<String>, thread::JoinHandle<()>)
{
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind failing file search fixture");
    let port = listener.local_addr().expect("gateway fixture address").port();
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        let (mut stream, request) = loop {
            let (mut stream, _) = listener.accept().expect("accept failing file search request");
            let request = read_request(&mut stream);
            if request.path.starts_with("/v1/chat/collaboration/agents") {
                write_response(
                    &mut stream,
                    "application/json",
                    r#"{"agents":[],"modes":[],"actions":[]}"#,
                );
                continue;
            }
            break (stream, request);
        };
        sender.send(request.path).expect("record failing file search request");
        write_status_response(
            &mut stream,
            "503 Service Unavailable",
            "application/json",
            r#"{"message":"index unavailable"}"#,
        );
    });
    (GatewayEndpoint::new("127.0.0.1", port), receiver, handle)
}

fn session_diff_fixture() -> (GatewayEndpoint, mpsc::Receiver<String>, thread::JoinHandle<()>) {
    session_diff_response_fixture(
        "200 OK",
        r#"[{"file":"src/lib.rs","before":"old value\n","after":"new value\n","additions":1,"deletions":1,"status":"modified"}]"#,
        Duration::from_millis(100),
    )
}

fn session_diff_response_fixture(
    status: &'static str,
    body: &'static str,
    delay: Duration,
) -> (GatewayEndpoint, mpsc::Receiver<String>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind session diff gateway fixture");
    let port = listener.local_addr().expect("gateway fixture address").port();
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept session diff request");
        let request = read_request(&mut stream);
        sender.send(request.path).expect("record session diff request");
        thread::sleep(delay);
        write_status_response(&mut stream, status, "application/json", body);
    });
    (GatewayEndpoint::new("127.0.0.1", port), receiver, handle)
}

fn out_of_order_doctor_fixture() -> (GatewayEndpoint, mpsc::Receiver<String>, thread::JoinHandle<()>)
{
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind doctor gateway fixture");
    let port = listener.local_addr().expect("doctor fixture address").port();
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        let (mut stale_stream, _) = listener.accept().expect("accept stale doctor request");
        let stale_request = read_request(&mut stale_stream);
        sender.send(stale_request.path).expect("record stale doctor request");

        let (mut latest_stream, _) = listener.accept().expect("accept latest doctor request");
        let latest_request = read_request(&mut latest_stream);
        sender.send(latest_request.path).expect("record latest doctor request");

        write_response(
            &mut latest_stream,
            "application/json",
            r#"{"results":[{"severity":"ok","category":"gateway","message":"latest result"}],"summary":{"ok":1,"warnings":0,"errors":0}}"#,
        );
        thread::sleep(Duration::from_millis(100));
        write_response(
            &mut stale_stream,
            "application/json",
            r#"{"results":[{"severity":"error","category":"gateway","message":"stale result"}],"summary":{"ok":0,"warnings":0,"errors":1}}"#,
        );
    });
    (GatewayEndpoint::new("127.0.0.1", port), receiver, handle)
}

fn doctor_error_fixture() -> (GatewayEndpoint, mpsc::Receiver<String>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind doctor error fixture");
    let port = listener.local_addr().expect("doctor error fixture address").port();
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept failed doctor request");
        let request = read_request(&mut stream);
        sender.send(request.path).expect("record failed doctor request");
        write_status_response(
            &mut stream,
            "503 Service Unavailable",
            "application/json",
            r#"{"message":"token=super-secret Authorization=Bearer super-secret"}"#,
        );
    });
    (GatewayEndpoint::new("127.0.0.1", port), receiver, handle)
}

fn workflow_gateway_fixture()
-> (GatewayEndpoint, mpsc::Receiver<RecordedRequest>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind workflow gateway fixture");
    let port = listener.local_addr().expect("workflow fixture address").port();
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        for body in [
            concat!(
                "data: {\"event\":\"workflow_started\",\"task_id\":\"task-1\",\"workflow_run_id\":\"run-1\",\"data\":{}}\n\n",
                "data: {\"event\":\"node_started\",\"task_id\":\"task-1\",\"workflow_run_id\":\"run-1\",\"data\":{\"title\":\"Prepare\"}}\n\n",
                "data: {\"event\":\"text_chunk\",\"task_id\":\"task-1\",\"workflow_run_id\":\"run-1\",\"data\":{\"text\":\"deployed\"}}\n\n",
                "data: {\"event\":\"node_finished\",\"task_id\":\"task-1\",\"workflow_run_id\":\"run-1\",\"data\":{\"title\":\"Prepare\"}}\n\n",
                "data: {\"event\":\"custom_progress\",\"percent\":50}\n\n",
                "data: {\"event\":\"workflow_finished\",\"task_id\":\"task-1\",\"workflow_run_id\":\"run-1\",\"data\":{\"status\":\"running\",\"pause\":{\"node_id\":\"approval\",\"title\":\"Review\",\"form_token\":\"secret-token\",\"form\":{},\"actions\":[]}}}\n\n",
                "data: {\"event\":\"message_end\",\"id\":\"event-1\",\"task_id\":\"task-1\",\"message_id\":\"message-1\",\"conversation_id\":\"conversation-1\",\"metadata\":{}}\n\n"
            ),
            concat!(
                "data: {\"event\":\"workflow_started\",\"task_id\":\"task-2\",\"workflow_run_id\":\"run-2\",\"data\":{}}\n\n",
                "data: {\"event\":\"error\",\"task_id\":\"task-2\",\"status\":500,\"code\":\"workflow_failed\",\"message\":\"workflow exploded\"}\n\n"
            ),
        ] {
            let (mut stream, _) = listener.accept().expect("accept Workflow stream");
            let request = read_request(&mut stream);
            sender.send(request).expect("record Workflow request");
            write_response(&mut stream, "text/event-stream", body);

            let (mut save_stream, _) = listener.accept().expect("accept Workflow snapshot save");
            let save = read_request(&mut save_stream);
            assert!(save.path.starts_with("/v1/session/runner-session/ui"));
            write_response(&mut save_stream, "application/json", "true");
        }
    });
    (GatewayEndpoint::new("127.0.0.1", port), receiver, handle)
}

fn workspace_file_runner_fixture()
-> (GatewayEndpoint, mpsc::Receiver<String>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind workspace file runner fixture");
    let port = listener.local_addr().expect("workspace file runner address").port();
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        let (mut list_stream, _) = listener.accept().expect("accept workspace listing");
        let list = read_request(&mut list_stream);
        sender.send(list.path).expect("record workspace listing");
        write_response(
            &mut list_stream,
            "application/json",
            r#"[{"path":"src/lib.rs","name":"lib.rs","type":"file"}]"#,
        );

        let (mut read_stream, _) = listener.accept().expect("accept workspace read");
        let read = read_request(&mut read_stream);
        sender.send(read.path).expect("record workspace read");
        write_response(
            &mut read_stream,
            "application/json",
            r#"{"root_directory":"/workspace","path":"src/lib.rs","content":"pub fn gateway_file() {}"}"#,
        );
    });
    (GatewayEndpoint::new("127.0.0.1", port), receiver, handle)
}

fn cron_history_runner_fixture() -> (GatewayEndpoint, mpsc::Receiver<String>, thread::JoinHandle<()>)
{
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind Cron history fixture");
    let port = listener.local_addr().expect("Cron history address").port();
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept Cron history request");
        let request = read_request(&mut stream);
        sender.send(request.path).expect("record Cron history request");
        write_response(
            &mut stream,
            "application/json",
            r#"{"runs":[{"id":7,"job_id":"cron/owned","started_at":"start","finished_at":"finish","status":"ok","output":"nightly complete","duration_ms":12}]}"#,
        );
    });
    (GatewayEndpoint::new("127.0.0.1", port), receiver, handle)
}

fn task_detail_runner_fixture()
-> (GatewayEndpoint, mpsc::Receiver<Vec<String>>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind task detail fixture");
    let port = listener.local_addr().expect("task detail address").port();
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        let mut paths = Vec::new();
        for _ in 0..3 {
            let (mut stream, _) = listener.accept().expect("accept task detail request");
            let request = read_request(&mut stream);
            let body = if request.path.ends_with("/task-graph") {
                r#"{"project_id":"project-one","edges":[],"tasks":[{"task_id":"task/owned","status":"running","readiness":"ready"}]}"#
            } else if request.path.ends_with("/logs") {
                r#"{"task_id":"task/owned","logs":[{"task_id":"task/owned","seq_no":1,"timestamp_ms":2,"to_status_key":"completed","status_to":"completed","message":"completed safely"}]}"#
            } else if request.path.ends_with("/artifacts") {
                r#"{"task_id":"task/owned","artifacts":[{"task_id":"task/owned","run_id":"run-1","kind":"report","name":"report.txt","path":"/tmp/report.txt","payload":{"content":"must not render"},"created_at_ms":3}]}"#
            } else {
                panic!("unexpected task detail request: {}", request.path);
            };
            paths.push(request.path);
            write_response(&mut stream, "application/json", body);
        }
        sender.send(paths).expect("record task detail requests");
    });
    (GatewayEndpoint::new("127.0.0.1", port), receiver, handle)
}

fn runner_cron_job(id: &str) -> CronJobDto {
    CronJobDto {
        timezone: None,
        anchor_date: None,
        weekdays: None,
        hour: None,
        minute: None,
        starts_at: None,
        ends_at: None,

        id: id.to_string(),
        name: Some(format!("Nightly {id}")),
        job_type: "command".to_string(),
        schedule_kind: "cron".to_string(),
        expression: "0 0 * * *".to_string(),
        at: None,
        every_ms: None,
        command: "deploy".to_string(),
        prompt: None,
        model: Some("auto".to_string()),
        reasoning_effort: None,
        acp_model_source: None,
        acp_native_selection: None,
        tool_ids: None,
        agent: None,
        acp_agent: None,
        project_path: Some("/workspace".to_string()),
        wake: true,
        fallbacks: Vec::new(),
        full_access: false,
        delivery_mode: "ui".to_string(),
        delivery_channel: None,
        delivery_to: None,
        delivery_best_effort: true,
        delete_after_run: false,
        next_run: "tomorrow".to_string(),
        last_run: None,
        last_status: Some("ok".to_string()),
        last_output: None,
        enabled: true,
    }
}

fn out_of_order_workspace_files_fixture()
-> (GatewayEndpoint, mpsc::Receiver<Vec<String>>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind stale workspace files fixture");
    let port = listener.local_addr().expect("stale workspace files address").port();
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        let mut requests = Vec::new();
        let mut old_stream = None;
        let mut new_stream = None;
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().expect("accept workspace listing");
            let request = read_request(&mut stream);
            if request.path.ends_with("path=old") {
                old_stream = Some(stream);
            } else if request.path.ends_with("path=new") {
                new_stream = Some(stream);
            } else {
                panic!("unexpected workspace listing: {}", request.path);
            }
            requests.push(request.path);
        }
        sender.send(requests).expect("record concurrent workspace listings");
        write_response(
            &mut new_stream.expect("new workspace listing"),
            "application/json",
            r#"[{"path":"new/new.rs","name":"new.rs","type":"file"}]"#,
        );
        thread::sleep(Duration::from_millis(100));
        write_response(
            &mut old_stream.expect("old workspace listing"),
            "application/json",
            r#"[{"path":"old/old.rs","name":"old.rs","type":"file"}]"#,
        );
    });
    (GatewayEndpoint::new("127.0.0.1", port), receiver, handle)
}

fn render_widget(app: &V3GatewayApp) -> String {
    let area = Rect::new(0, 0, 80, 18);
    let mut buffer = Buffer::empty(area);
    app.widget().render(area, &mut buffer);
    buffer.content.iter().map(|cell| cell.symbol()).collect()
}

fn transcript_text(app: &V3GatewayApp) -> String {
    app.transcript_lines(240, true).iter().map(ToString::to_string).collect::<String>()
}

struct RecordedRequest {
    path: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl RecordedRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

fn read_request(stream: &mut TcpStream) -> RecordedRequest {
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 1024];
    let header_end = loop {
        let read = stream.read(&mut buffer).expect("read gateway request");
        assert!(read > 0, "gateway request closed before headers");
        bytes.extend_from_slice(&buffer[..read]);
        if let Some(index) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break index;
        }
    };
    let headers = String::from_utf8_lossy(&bytes[..header_end]).into_owned();
    let mut lines = headers.lines();
    let path = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .expect("gateway request path")
        .to_string();
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.to_string(), value.trim().to_string()))
        .collect::<Vec<_>>();
    let content_length = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.parse::<usize>().ok())
        .unwrap_or_default();
    let body_start = header_end.saturating_add(4);
    while bytes.len().saturating_sub(body_start) < content_length {
        let read = stream.read(&mut buffer).expect("read gateway request body");
        assert!(read > 0, "gateway request closed before body");
        bytes.extend_from_slice(&buffer[..read]);
    }
    let body = String::from_utf8(bytes[body_start..body_start + content_length].to_vec())
        .expect("gateway request body utf8");
    RecordedRequest { path, headers, body }
}

fn write_response(stream: &mut TcpStream, content_type: &str, body: &str) {
    write_status_response(stream, "200 OK", content_type, body);
}

fn write_status_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).expect("write gateway response");
}

#[test]
fn tui_first_response_failure_keeps_the_draft_and_replay_publishes_one_session() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("first response fixture");
    let endpoint = GatewayEndpoint::new("127.0.0.1", listener.local_addr().unwrap().port());
    let runtime = GatewayUiRuntime::new(
        GatewayClient::new(endpoint).unwrap(),
        GatewaySessionSeed::new(PathBuf::from("/workspace")),
    );
    let state = initial_tui_state(&runtime);
    let mut app = V3GatewayApp::new(runtime, state);
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));
    let server = thread::spawn(move || {
        let mut first_request_id = None;
        let mut retry_request_id = None;
        let mut session_id = None;
        let mut published = false;
        let mut preview_reads = 0;
        let mut history_reads = 0;
        let mut source_read = false;
        while history_reads < 2 || preview_reads < 2 || !source_read {
            let (mut stream, _) = listener.accept().expect("fixture request");
            let request = read_request(&mut stream);
            match request.path.as_str() {
                "/v1/chat/stream?directory=%2Fworkspace" => {
                    let body: serde_json::Value = serde_json::from_str(&request.body).unwrap();
                    let id = body["session_id"].as_str().expect("draft id");
                    let key = request.header("x-vw-stream-request-id").unwrap();
                    let messages = body["messages"].as_array().unwrap();
                    assert_eq!(messages.len(), 1, "failed turns stay in the local transcript");
                    assert_eq!(messages[0]["content"], "修复终端标题");
                    let sse = if let Some(session_id) = session_id.as_deref() {
                        assert_eq!(session_id, id, "all attempts use the original draft id");
                        assert_ne!(first_request_id.as_deref(), Some(key));
                        if let Some(retry) = retry_request_id.as_deref() {
                            assert_eq!(retry, key, "replay must use the original retry request");
                            assert_eq!(request.header("last-event-id"), Some("1"));
                            published = true;
                            "id: 2\ndata: {\"type\":\"chat.done\",\"finish_reason\":\"stop\"}\n\n"
                        } else {
                            retry_request_id = Some(key.to_string());
                            "id: 1\ndata: {\"type\":\"chat.delta\",\"delta\":\"recovered answer\"}\n\n"
                        }
                    } else {
                        session_id = Some(id.to_string());
                        first_request_id = Some(key.to_string());
                        "id: 1\ndata: {\"type\":\"chat.error\",\"error\":\"first response failed\"}\n\n"
                    };
                    write_response(&mut stream, "text/event-stream", sse);
                }
                "/v1/session/ui-previews?directory=%2Fworkspace" => {
                    let history = if published {
                        serde_json::json!([{
                            "id": session_id, "title": "修复终端标题", "last_content": "修复终端标题",
                            "updated_ms": 1, "message_count": 2, "call_count": 0
                        }])
                    } else {
                        serde_json::json!([])
                    };
                    write_response(&mut stream, "application/json", &history.to_string());
                }
                "/v1/session?directory=%2Fworkspace" => {
                    assert!(published, "only published history requires a source lookup");
                    source_read = true;
                    let info = super::session_restore_tests::navigation_info(
                        session_id.as_deref().unwrap(),
                        "ordinary",
                        None,
                    );
                    write_response(
                        &mut stream,
                        "application/json",
                        &serde_json::json!([info]).to_string(),
                    );
                }
                "/v1/session/archived?directory=%2Fworkspace" => {
                    history_reads += 1;
                    write_response(&mut stream, "application/json", "[]");
                }
                path if path
                    == format!(
                        "/v1/session/{}/preview?directory=%2Fworkspace",
                        session_id.as_deref().unwrap()
                    ) =>
                {
                    assert!(published, "no title or preview requests during a failed turn");
                    preview_reads += 1;
                    let title = if preview_reads == 1 { "" } else { "修复终端标题" };
                    let preview = serde_json::json!({
                        "id": session_id, "title": title, "last_content": "修复终端标题",
                        "updated_ms": 1, "message_count": 2, "call_count": 0
                    });
                    write_response(&mut stream, "application/json", &preview.to_string());
                }
                path => panic!("unexpected request: {path}"),
            }
        }
    });

    runner.request_session_bootstrap(&mut app);
    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "修复终端标题".into(), attachments: Vec::new() },
    );
    drain_until(&mut runner, &mut app, |runner, _| !runner.has_active_stream());
    let id = app.runtime().session_id().expect("bound draft id").to_owned();
    assert_eq!(app.widget().draft(), "修复终端标题");
    assert_eq!(app.state().session.title, "");
    assert!(transcript_text(&app).contains("first response failed"));
    assert!(app.runtime().session_resume_candidates_blocking().unwrap().is_empty());

    let retry = app.widget().draft().to_owned();
    app.widget_mut().replace_draft("");
    runner.execute_action(&mut app, V3Action::Submit { text: retry, attachments: Vec::new() });
    drain_until(&mut runner, &mut app, |runner, _| !runner.has_active_stream());
    assert_eq!(app.runtime().session_id(), Some(id.as_str()));
    assert!(app.state().session.title.is_empty(), "preview is display-only");
    assert_eq!(app.state().session.first_response_preview.as_deref(), Some("修复终端标题"));
    assert_eq!(transcript_text(&app).matches("recovered answer").count(), 1);
    drain_until(&mut runner, &mut app, |_, app| app.runtime().title() == Some("修复终端标题"));
    let candidates = app.runtime().session_resume_candidates_blocking().unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].id, id);
    assert_eq!(candidates[0].title, "修复终端标题");
    server.join().unwrap();
}

#[test]
fn collab_22_runner_ignores_late_catalog_and_queues_only_on_tab() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = GatewayEndpoint::new("127.0.0.1", listener.local_addr().unwrap().port());
    let (tx, rx) = mpsc::channel();
    let server = thread::spawn(move || {
        let mut old = None;
        for _ in 0..4 {
            let (mut stream, _) = listener.accept().unwrap();
            let path = read_request(&mut stream).path;
            if path.starts_with("/v1/chat/collaboration/agents") {
                if old.is_none() {
                    old = Some(stream);
                    tx.send(()).unwrap();
                } else {
                    write_response(
                        &mut stream,
                        "application/json",
                        r#"{"agents":[{"key":"fresh","display_name":"Astra","runtime":"local","model_source":"inherited"}],"modes":["direct"],"actions":[]}"#,
                    );
                }
            } else {
                assert!(path.starts_with("/v1/find/file"));
                write_response(&mut stream, "application/json", "[]");
            }
        }
        write_response(
            &mut old.unwrap(),
            "application/json",
            r#"{"agents":[],"modes":[],"actions":[]}"#,
        );
    });
    let mut app = test_app(endpoint);
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));

    for token in ["@a", "@as"] {
        app.widget_mut().replace_draft(token);
        runner.execute_action(
            &mut app,
            V3Action::FileSearchQueryChanged { query: Some(token[1..].into()) },
        );
        if token == "@a" {
            rx.recv_timeout(Duration::from_secs(3)).unwrap();
        }
    }
    server.join().unwrap();
    drain_until(&mut runner, &mut app, |_, app| render_widget(app).contains("Astra"));
    runner.install_test_stream([]);
    app.widget_mut().set_status(vw_tui::V3ChatStatus::running("running", None));
    let select = app.widget_mut().handle_key_event(KeyEvent::from(KeyCode::Enter));
    assert_eq!(select, V3Action::FileSearchQueryChanged { query: None });
    runner.execute_action(&mut app, select);
    assert_eq!(app.widget().draft(), "@Astra");
    assert!(app.state().messages.is_empty());
    assert_eq!(app.widget().queued_input_count(), 0);
    let action = app.widget_mut().handle_key_event(KeyEvent::from(KeyCode::Tab));
    runner.execute_action(&mut app, action);
    let message = app.widget_mut().pop_queued_message().unwrap();
    let super::controller::TuiControllerCommand::SubmitBoundPrompt(prompt) =
        app.handle_action(message.into_action(false)).unwrap()
    else {
        panic!("submit")
    };
    assert_eq!(prompt.mentions[0].key, "fresh");
}

#[test]
fn collab_22_directory_switch_requires_revalidation_even_for_identical_labels() {
    let mut app = test_app(GatewayEndpoint::new("127.0.0.1", 9));
    let mut agent = vw_tui::CollaborationAgent {
        key: "original".into(),
        display_name: "Astra".into(),
        runtime: "local".into(),
        model_source: vw_tui::CollaborationModelSource::Inherited,
        unavailable_reason: None,
        effective_model: None,
    };
    app.widget_mut().handle_paste("@As".into());
    app.widget_mut().set_agent_matches("As", std::slice::from_ref(&agent));
    app.widget_mut().handle_key_event(KeyEvent::from(KeyCode::Enter));
    let runtime = GatewayUiRuntime::new(
        GatewayClient::new(GatewayEndpoint::new("127.0.0.1", 9)).unwrap(),
        GatewaySessionSeed::new(PathBuf::from("/other")),
    );
    app.commit_directory_switch(super::app::DirectorySwitchBootstrap::new(runtime, TuiState::default()));
    assert!(app.widget().needs_agent_catalog());
    agent.key = "different".into();
    assert!(!app.widget_mut().revalidate_agents(&[agent]));
    assert_eq!(app.widget_mut().handle_key_event(KeyEvent::from(KeyCode::Enter)), V3Action::None);
    assert_eq!(app.widget().snapshot_message().mentions[0].key, "original");
}

fn collab_30_frame(request: &str, run: &str, seq: u64, status: &str) -> serde_json::Value {
    serde_json::json!({"type":"chat.collaboration","parent_session_id":"runner-session",
        "parent_message_id":format!("message-{run}"),"request_id":request,"run_id":run,
        "seq":seq,"status":status,"plan_version":1,"created_at_ms":1,"updated_at_ms":2,
        "summary":format!("answer-{run}"),"actions":["stop"],"changed_attempts":[]})
}

fn serve_collab_catalog(listener: &TcpListener) {
    let (mut socket, _) = listener.accept().unwrap();
    assert_eq!(
        read_request(&mut socket).path,
        "/v1/chat/collaboration/agents?directory=%2Fworkspace"
    );
    write_response(
        &mut socket,
        "application/json",
        r#"{"agents":[{"key":"review","display_name":"星","runtime":"local","model_source":"inherited"}],"modes":["direct","plan"],"actions":["stop"]}"#,
    );
}

#[test]
fn collab_30_submit_attachment_reconnect_and_queue_are_isolated() {
    queued_collaboration_transcript();
}

#[test]
fn collab_37_replayed_frames_commit_once_per_queued_request() {
    let transcript = queued_collaboration_transcript();
    assert_eq!(transcript.matches("Collaboration · Succeeded").count(), 2);
    assert!(!transcript.contains("Collaboration · Accepted"));
    assert!(
        transcript.find("answer-first").unwrap()
            < transcript.rfind("Collaboration · Succeeded").unwrap()
    );
    assert!(
        transcript.rfind("Collaboration · Succeeded").unwrap()
            < transcript.find("answer-second").unwrap()
    );
}

fn queued_collaboration_transcript() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = GatewayEndpoint::new("127.0.0.1", listener.local_addr().unwrap().port());
    let runtime = GatewayUiRuntime::new(
        GatewayClient::new(endpoint).unwrap(),
        GatewaySessionSeed::new("/workspace".into()),
    );
    let mut app = V3GatewayApp::new(runtime, TuiState::default());
    app.state_mut().project.workspace_root = Some("/workspace".into());
    app.state_mut().session_options.model = Some("provider/main".into());
    app.state_mut().session_options.delegate_agent = Some("main".into());
    let server = thread::spawn(move || {
        let mut ids = vec![];
        for run in ["first", "second"] {
            serve_collab_catalog(&listener);
            let (mut socket, _) = listener.accept().unwrap();
            let req = read_request(&mut socket);
            assert_eq!(req.path, "/v1/chat/collaboration/stream?directory=%2Fworkspace");
            let id = req.header("x-vw-stream-request-id").unwrap();
            ids.push(id.to_owned());
            let body: serde_json::Value = serde_json::from_str(&req.body).unwrap();
            let intent = &body["options"]["collaboration"];
            assert_eq!(body["agent"], "main");
            assert_eq!(body["model"], "provider/main");
            if run == "first" {
                assert!(body.get("session_id").is_none());
                assert_eq!(intent["mode"], "direct");
                assert_eq!(intent["body"], "请@星 审查");
                assert_eq!(
                    intent["selection"]["mentions"][0],
                    serde_json::json!({"key":"review","label":"@星","start":3,"end":7})
                );
                assert_eq!(body["messages"][0]["content"][1]["type"], "image");
            } else {
                assert_eq!(body["session_id"], "runner-session");
                assert_eq!(intent["mode"], "plan");
                assert_eq!(intent["body"], "继续");
                assert!(intent.get("selection").is_none());
            }
            let accepted = format!("id: 1\ndata: {}\n\n", collab_30_frame(id, run, 1, "accepted"));
            if run == "first" {
                write_response(&mut socket, "text/event-stream", &accepted);
                drop(socket);
                socket = listener.accept().unwrap().0;
                let retry = read_request(&mut socket);
                assert_eq!(retry.header("last-event-id"), Some("1"));
                assert_eq!(retry.header("x-vw-stream-request-id"), Some(id));
                assert_eq!(retry.body, req.body);
            }
            let done = collab_30_frame(id, run, 2, "succeeded");
            write_response(
                &mut socket,
                "text/event-stream",
                &format!(
                    "{accepted}id: 2\ndata: {{\"type\":\"chat.delta\",\"delta\":\"answer-{run}\"}}\n\nid: 3\ndata: {done}\n\nid: 4\ndata: {done}\n\nid: 5\ndata: {{\"type\":\"chat.done\"}}\n\n"
                ),
            );
            if run == "first" {
                drop(socket);
                let (mut preview, _) = listener.accept().unwrap();
                assert_eq!(
                    read_request(&mut preview).path,
                    "/v1/session/runner-session/preview?directory=%2Fworkspace"
                );
                write_response(
                    &mut preview,
                    "application/json",
                    r#"{"id":"runner-session","title":"Collaboration","last_content":"answer-first","updated_ms":1,"message_count":2,"call_count":0}"#,
                );
            }
        }
        assert_ne!(ids[0], ids[1]);
    });
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));
    let mut message = vw_tui::UserMessage::new(
        "/collab 请@星 审查",
        vec![vw_tui::V3Attachment {
            kind: vw_tui::V3AttachmentKind::Image,
            label: "a.png".into(),
            path: None,
            media_type: Some("image/png".into()),
            text: None,
            bytes: Some(vec![1, 2, 3]),
        }],
    );
    message.mentions.push(vw_tui::CollaborationMention {
        key: "review".into(),
        label: "@星".into(),
        start: 11,
        end: 15,
    });
    runner.execute_action(&mut app, message.into_action(false));
    runner.execute_action(
        &mut app,
        V3Action::Queue { text: "/collab 继续".into(), attachments: vec![] },
    );
    drain_until(&mut runner, &mut app, |r, a| {
        !r.has_active_stream() && a.widget().queued_input_count() == 0
    });
    server.join().unwrap();
    let transcript =
        app.transcript_lines(100, true).iter().map(ToString::to_string).collect::<String>();
    for answer in ["answer-first", "answer-second"] {
        assert_eq!(transcript.matches(answer).count(), 1);
    }
    transcript
}

#[test]
fn collab_30_interrupt_stops_only_owned_run_and_waits_for_terminal() {
    stop_owned_collaboration(|runner, app| {
        runner.execute_action(app, V3Action::Interrupt);
    });
}

#[test]
fn collab_37_stop_selection_waits_for_gateway_cancellation() {
    stop_owned_collaboration(|runner, app| {
        for code in [KeyCode::F(6), KeyCode::Esc, KeyCode::F(6), KeyCode::Enter] {
            let event = Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
            apply_ready_terminal_events(app, runner, event, || Ok(None)).unwrap();
            assert_eq!(app.widget().has_overlay(), code == KeyCode::F(6));
        }
    });
}

fn stop_owned_collaboration(stop: impl FnOnce(&mut ActiveRunner, &mut V3GatewayApp)) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut app =
        test_app(GatewayEndpoint::new("127.0.0.1", listener.local_addr().unwrap().port()));
    let server = thread::spawn(move || {
        serve_collab_catalog(&listener);
        let (mut stream, _) = listener.accept().unwrap();
        let req = read_request(&mut stream);
        let id = req.header("x-vw-stream-request-id").unwrap();
        let accepted = collab_30_frame(id, "owned", 1, "accepted");
        write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\nid: 1\ndata: {accepted}\n\n").unwrap();
        stream.flush().unwrap();
        let (mut socket, _) = listener.accept().unwrap();
        let stop = read_request(&mut socket);
        assert_eq!(
            stop.path,
            "/v1/session/runner-session/collaborations/owned/stop?directory=%2Fworkspace"
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&stop.body).unwrap(),
            serde_json::json!({"expected_seq":1})
        );
        let mut snapshot = accepted;
        snapshot.as_object_mut().unwrap().remove("type");
        snapshot.as_object_mut().unwrap().remove("changed_attempts");
        snapshot["attempts"] = serde_json::json!([]);
        write_response(&mut socket, "application/json", &snapshot.to_string());
        let cancelled = collab_30_frame(id, "owned", 2, "cancelled");
        write!(stream, "id: 2\ndata: {cancelled}\n\nid: 3\ndata: {{\"type\":\"chat.done\"}}\n\n")
            .unwrap();
    });
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));
    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/collab review".into(), attachments: vec![] },
    );
    drain_until(&mut runner, &mut app, |r, _| r.collaboration_view().is_some_and(|v| v.seq() == 1));
    stop(&mut runner, &mut app);
    assert!(runner.has_active_stream());
    drain_until(&mut runner, &mut app, |r, _| !r.has_active_stream());
    server.join().unwrap();
    let lines =
        app.transcript_lines(100, false).iter().map(ToString::to_string).collect::<String>();
    assert_eq!(lines.matches("Collaboration · Cancelled").count(), 1);
    assert_eq!(
        runner.collaboration_view().unwrap().terminal(),
        Some(vw_api_session::CollaborationStatus::Cancelled)
    );
}

#[test]
fn collab_30_conflicts_keep_draft_and_plain_agent_tool_stays_chat() {
    use cli_interaction_model::session_mode::WorkflowMode;
    let mut app = test_app(GatewayEndpoint::new("127.0.0.1", 9));
    let submit = |text: &str| V3Action::Submit { text: text.into(), attachments: vec![] };
    assert!(app.handle_action(submit("/collab ")).is_err());
    app.state_mut().session_options.workflow_mode = WorkflowMode::Enabled;
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));
    runner.execute_action(&mut app, submit("/collab review"));
    assert_eq!(app.widget().draft(), "/collab review");
    assert!(!runner.has_active_stream());
    app.state_mut().session_options.workflow_mode = WorkflowMode::Disabled;
    app.state_mut().session_options.set_subagent_mode(true);
    let cmd = app.handle_action(submit("ask @星")).unwrap();
    let request = app.request_for_command(&cmd).unwrap();
    assert!(request.collaboration().unwrap().is_none());
    assert_eq!(request.allowed_tools.unwrap(), ["AgentTool"]);
}

#[test]
fn collab_30_switch_drops_late_catalog_before_post() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = GatewayEndpoint::new("127.0.0.1", listener.local_addr().unwrap().port());
    let mut app = test_app(endpoint.clone());
    let mut runner = ActiveRunner::new_with_editor(Arc::new(|_| Ok(None)));
    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/collab review".into(), attachments: vec![] },
    );
    let runtime = GatewayUiRuntime::new(
        GatewayClient::new(endpoint).unwrap(),
        GatewaySessionSeed::new("/other".into()),
    );
    app.commit_directory_switch(super::app::DirectorySwitchBootstrap::new(
        runtime,
        TuiState::default(),
    ));
    serve_collab_catalog(&listener);
    runner.drain(&mut app);
    assert!(!runner.has_active_stream());
    assert!(app.state().messages.is_empty());
    assert!(app.runtime().session_id().is_none());
}

#[test]
fn collab_30_editor_preserves_bound_identity_and_rejects_tag_changes() {
    let mut app = test_app(GatewayEndpoint::new("127.0.0.1", 9));
    let agent = vw_tui::CollaborationAgent {
        key: "review".into(),
        display_name: "Astra".into(),
        runtime: "local".into(),
        model_source: vw_tui::CollaborationModelSource::Inherited,
        unavailable_reason: None,
        effective_model: None,
    };
    app.widget_mut().handle_paste("@As".into());
    app.widget_mut().set_agent_matches("As", std::slice::from_ref(&agent));
    app.widget_mut().handle_key_event(KeyEvent::from(KeyCode::Enter));
    let mut msg = app.widget().snapshot_message();
    let draft = &mut msg.editor.as_mut().unwrap().0;
    assert!(!draft.apply_external_edit("@Another"));
    assert!(draft.apply_external_edit("请@Astra"));
    app.widget_mut().restore_message(msg);
    assert!(app.widget().needs_agent_catalog());
    assert!(app.widget_mut().revalidate_agents(&[agent]));
    let tag = app.widget().snapshot_message().mentions.remove(0);
    assert_eq!(tag.key, "review");
    assert_eq!(tag.start, 3);
}

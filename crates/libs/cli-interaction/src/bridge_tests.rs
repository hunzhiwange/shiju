use std::path::PathBuf;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc,
    thread,
};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde_json::json;
use vw_gateway_client::{GatewayChatStreamEvent, GatewayClient, GatewayEndpoint};
use session_ui_types::{ChatMessage, ChatRole, ChatSession};
use vw_tui::{V3Action, V3ApprovalDecision, V3Event, V3FileChange, V3UserInputAnswer};

use super::app::V3GatewayApp;
use super::bridge::{GatewayV3Bridge, structured_patch_diff};
use super::controller::{TuiControllerCommand, TuiOverlayCommand};
use cli_interaction_model::permission::{
    PermissionDecision, PermissionPreviewKind, PermissionQueue, PermissionRequest,
};
use cli_interaction_model::{
    PermissionMode, UiMessage, UiOverlay, UiPermissionOverlay, UiQuestionOption, UiQuestionOverlay,
    UiQuestionPrompt, UiTurnTerminal,
};
use cli_gateway_transport::gateway::{GatewaySessionSeed, GatewayUiRuntime};
use cli_interaction_state::TuiState;

#[test]
fn tui_gateway_bridge_preserves_request_and_terminal_semantics() {
    let endpoint = GatewayEndpoint::new("127.0.0.1", 9);
    let client = GatewayClient::new(endpoint).expect("test gateway client");
    let runtime = GatewayUiRuntime::new(
        client,
        GatewaySessionSeed::new(PathBuf::from("/workspace"))
            .with_id(Some("session-13".to_string())),
    );
    let mut state = TuiState::default();
    state.session.session_id = Some("session-13".to_string());
    state.project.workspace_root = Some(PathBuf::from("/workspace"));
    state.status.model_name = Some("openai/gpt-5.6".to_string());
    state.session_options.permission_mode = PermissionMode::Plan;
    state.session_options.set_full_access(false);
    state.session_options.set_subagent_mode(true);
    state.session_options.delegate_agent = Some("researcher".to_string());
    state.session_options.select_acp_backend(Some("codex".to_string()));

    let display = GatewayV3Bridge::session_display_data(&runtime, &state);
    assert_eq!(display.version, product_version::VERSION);
    assert_eq!(display.cwd, PathBuf::from("/workspace"));
    assert_eq!(display.gateway_endpoint, "127.0.0.1:9");
    assert_eq!(display.model, "codex · openai/gpt-5.6");
    assert_eq!(display.permissions, "Plan · workspace write");
    assert_eq!(display.session_id.as_deref(), Some("session-13"));
    assert!(!display.resumed);

    let mut app = V3GatewayApp::new(runtime, state);
    assert_eq!(app.runtime().session_id(), Some("session-13"));

    let submit = app
        .handle_action(V3Action::Submit {
            text: "bridge prompt".to_string(),
            attachments: Vec::new(),
        })
        .expect("TUI submit maps through the controller");
    let request = app.request_for_command(&submit).expect("submit builds a gateway request");
    assert_eq!(request.session_id.as_ref().map(AsRef::as_ref), Some("session-13"));
    assert_eq!(request.model.as_deref(), Some("openai/gpt-5.6"));
    assert_eq!(request.agent.as_deref(), Some("researcher"));
    assert_eq!(request.allowed_tools, Some(vec!["AgentTool".to_string(), "todowrite".to_string()]));
    assert_eq!(request.acp_allowed_tools, request.allowed_tools);
    let options = request.options.as_ref().expect("ACP and subagent options");
    assert_eq!(options["cwd"], "/workspace");
    assert_eq!(options["acp_force_new_session"], true);
    assert_eq!(options["acp_permission_mode"], "approve-reads");
    assert_eq!(options["allowed_tools"], json!(["AgentTool", "todowrite"]));
    assert_eq!(request.system.as_ref().map(Vec::len), Some(1));

    let cancel = app.handle_action(V3Action::Cancel).expect("cancel action");
    assert_eq!(cancel, TuiControllerCommand::CancelActiveSubmission);

    let file_search = app
        .handle_action(V3Action::FileSearchQueryChanged { query: Some("src".to_string()) })
        .expect("file search action");
    assert_eq!(
        file_search,
        TuiControllerCommand::FileSearchQueryChanged { query: Some("src".to_string()) }
    );
    let close_file_search = app
        .handle_action(V3Action::FileSearchQueryChanged { query: None })
        .expect("close file search action");
    assert_eq!(close_file_search, TuiControllerCommand::FileSearchQueryChanged { query: None });

    let mut permission_queue = PermissionQueue::default();
    permission_queue.replace(vec![PermissionRequest {
        id: "permission-13".to_string(),
        session_id: "session-13".to_string(),
        permission: "shell".to_string(),
        patterns: vec!["cargo test".to_string()],
        always_patterns: vec!["cargo *".to_string()],
        preview: PermissionPreviewKind::Shell,
        explanation: Some("run focused test".to_string()),
        debug: None,
    }]);
    app.state_mut().overlays.push(UiOverlay::Permissions(UiPermissionOverlay {
        queue: permission_queue,
        notice: None,
    }));
    let permission = app
        .handle_action(V3Action::ResolveApproval {
            request_id: "permission-13".to_string(),
            decision: V3ApprovalDecision::AllowForSession,
        })
        .expect("approval routes to the permission command");
    assert_eq!(
        permission,
        TuiControllerCommand::Overlay(TuiOverlayCommand::PermissionDecision {
            request_id: "permission-13".to_string(),
            decision: PermissionDecision::Always,
        })
    );

    app.state_mut().tasks.pending_questions.push(UiQuestionOverlay {
        request_id: "question-13".to_string(),
        session_id: "session-13".to_string(),
        prompts: vec![UiQuestionPrompt {
            header: "Target".to_string(),
            question: "Which target?".to_string(),
            options: vec![UiQuestionOption {
                label: "lib".to_string(),
                description: "library target".to_string(),
                preview: None,
            }],
            multiple: false,
            allow_custom_input: false,
        }],
        answers: vec![Vec::new()],
        tool: None,
        selected_index: 0,
    });
    let answer = app
        .handle_action(V3Action::AnswerUserInput {
            request_id: "question-13".to_string(),
            answers: vec![V3UserInputAnswer {
                question_id: "0".to_string(),
                values: vec!["lib".to_string()],
            }],
        })
        .expect("question answer routes to existing question submission");
    let TuiControllerCommand::Overlay(TuiOverlayCommand::QuestionSubmitted(question)) = answer
    else {
        panic!("expected existing question submission command");
    };
    assert_eq!(question.request_id, "question-13");
    assert_eq!(question.answers, vec![vec!["lib".to_string()]]);

    let first = app.accept_gateway_event(GatewayChatStreamEvent::Delta("hello ".to_string()));
    assert!(matches!(first.first(), Some(V3Event::TurnStarted { .. })));
    assert!(matches!(
        first.get(1),
        Some(V3Event::TextDelta { delta, .. }) if delta == "hello "
    ));
    let second = app.accept_gateway_event(GatewayChatStreamEvent::Delta("world".to_string()));
    assert_eq!(second.len(), 1, "turn start must not repeat for later deltas");
    assert!(matches!(
        second.first(),
        Some(V3Event::TextDelta { delta, .. }) if delta == "world"
    ));
    let terminal = app.accept_gateway_event(GatewayChatStreamEvent::Done {
        finish_reason: Some("stop".to_string()),
        usage: Some(json!({
            "input_tokens": 11,
            "output_tokens": 7,
            "cached_tokens": 3,
            "reasoning_tokens": 2
        })),
        message_id: Some("assistant-13".to_string()),
        parent_message_id: Some("user-13".to_string()),
    });
    assert!(matches!(terminal.as_slice(), [V3Event::TurnCompleted { .. }]));
    assert_eq!(
        app.state().status.turn_terminal,
        UiTurnTerminal::Done { finish_reason: Some("stop".to_string()) }
    );
    let assistant = app
        .state()
        .messages
        .iter()
        .find_map(|message| match message {
            UiMessage::Assistant(message) => Some(message),
            _ => None,
        })
        .expect("runtime pipeline keeps the assistant turn");
    assert_eq!(assistant.text, "hello world");
    assert_eq!(assistant.usage.input_tokens, 11);
    assert_eq!(assistant.usage.output_tokens, 7);
    assert_eq!(assistant.usage.cached_tokens, 3);
    assert_eq!(assistant.usage.reasoning_tokens, 2);
    assert_eq!(assistant.base.id.as_str(), "gateway:assistant-13");
    assert_eq!(assistant.base.parent_id.as_ref().map(|id| id.as_str()), Some("gateway:user-13"));
    let snapshot = app.state().to_chat_session();
    assert_eq!(snapshot.message_ids.last().and_then(Clone::clone).as_deref(), Some("assistant-13"));

    let display = GatewayV3Bridge::session_display_data(app.runtime(), app.state());
    assert_eq!(display.token_usage.input, 11);
    assert_eq!(display.token_usage.output, 7);
    assert_eq!(display.token_usage.cached, 3);
    assert_eq!(display.token_usage.reasoning, 2);
    assert!(display.resumed);

    let area = Rect::new(0, 0, 80, 18);
    let mut buffer = Buffer::empty(area);
    app.widget().render(area, &mut buffer);
    let rendered = buffer.content.iter().map(|cell| cell.symbol()).collect::<String>();
    assert!(rendered.contains(&format!(">_ ShiJu (v{})", product_version::VERSION)));
    assert!(rendered.contains("hello world"), "copied ChatWidget must render bridged deltas");
}

#[test]
fn tui_projects_typed_tools_and_hides_known_gateway_lifecycle_events() {
    let endpoint = GatewayEndpoint::new("127.0.0.1", 9);
    let client = GatewayClient::new(endpoint).expect("test gateway client");
    let runtime =
        GatewayUiRuntime::new(client, GatewaySessionSeed::new(PathBuf::from("/workspace")));
    let mut app = V3GatewayApp::new(runtime, TuiState::default());

    let step = app.accept_gateway_event(GatewayChatStreamEvent::Other(json!({
        "type": "chat.step_start",
        "step_index": 1,
        "created_ms": 100
    })));
    assert!(matches!(step.as_slice(), [V3Event::TurnStarted { .. }]));

    let tool = app.accept_gateway_event(GatewayChatStreamEvent::Other(json!({
        "type": "chat.tool",
        "step_index": 1,
        "call_id": "call-1",
        "name": "shell",
        "kind": "start",
        "status": "running",
        "occurred_ms": 101,
        "payload": {
            "status": "running",
            "title": "Run command",
            "input": {"command": "pwd"}
        }
    })));
    assert!(matches!(
        tool.as_slice(),
        [V3Event::ToolStarted { call_id, tool, command, .. }]
            if call_id == "call-1" && tool == "shell" && command.contains("pwd")
    ));

    let tool_complete = app.accept_gateway_event(GatewayChatStreamEvent::Other(json!({
        "type": "chat.tool",
        "step_index": 1,
        "call_id": "call-1",
        "name": "shell",
        "kind": "complete",
        "status": "completed",
        "occurred_ms": 111,
        "payload": {"status": "completed", "output": "/workspace", "exit_code": 0}
    })));
    assert!(matches!(
        tool_complete.as_slice(),
        [V3Event::ToolCompleted { call_id, output, duration_ms, .. }]
            if call_id == "call-1" && output == "/workspace" && *duration_ms == 10
    ));
    let rendered = app
        .transcript_lines(80, true)
        .into_iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("shell"));
    assert!(rendered.contains("pwd"));
    assert!(rendered.contains("/workspace"));
    assert!(!rendered.contains("gateway-tool"));
    assert!(!rendered.contains("duplicate tool"));

    for event in [
        GatewayChatStreamEvent::Other(json!({
            "type": "chat.post_tool_round",
            "step_index": 1
        })),
        GatewayChatStreamEvent::Other(json!({
            "type": "chat.step_finish",
            "step_index": 1,
            "finished_ms": 102,
            "usage": {},
            "finish_reason": "tool"
        })),
    ] {
        assert_eq!(app.accept_gateway_event(event), Vec::new());
    }

    let unknown = app.accept_gateway_event(GatewayChatStreamEvent::Other(json!({
        "type": "custom.event"
    })));
    assert!(matches!(
        unknown.as_slice(),
        [V3Event::Unknown { type_name, detail }]
            if type_name == "unknown_gateway_event" && detail.ends_with("custom.event")
    ));
}

#[test]
fn tui_failed_turn_persisted_and_api_error_json_render_cleanly_without_unknown_event() {
    let endpoint = GatewayEndpoint::new("127.0.0.1", 9);
    let client = GatewayClient::new(endpoint).expect("test gateway client");
    let runtime =
        GatewayUiRuntime::new(client, GatewaySessionSeed::new(PathBuf::from("/workspace")));
    let mut state = TuiState::default();
    state.session.session_id = Some("ses-failed".into());
    let mut app = V3GatewayApp::new(runtime, state);

    let started = app.accept_gateway_event(GatewayChatStreamEvent::Other(json!({
        "type": "chat.step_start",
        "step_index": 0,
        "created_ms": 100,
        "model": "alibaba-token-plan-cn/deepseek-v4.1-flash-1017"
    })));
    assert!(matches!(started.as_slice(), [V3Event::TurnStarted { .. }]));

    let persisted = app.accept_gateway_event(GatewayChatStreamEvent::Other(json!({
        "type": "chat.failed_turn_persisted",
        "session_id": "ses-failed",
        "message_id": "msg-assistant-403",
        "parent_message_id": "msg-user-403"
    })));
    assert!(persisted.is_empty(), "persisted turn event must not emit unknown_gateway_event");

    let failed = app.accept_gateway_event(GatewayChatStreamEvent::Error(
        json!({
            "name": "APIError",
            "message": "Invalid status code: 403 Forbidden",
            "status_code": 403,
            "is_retryable": false,
            "response_body": "API error: Some(403) - Invalid status code: 403 Forbidden",
            "metadata": {
                "source": "aisdk",
                "raw_error": "API error: Some(403) - Invalid status code: 403 Forbidden"
            }
        })
        .to_string(),
    ));
    assert!(matches!(
        failed.as_slice(),
        [V3Event::TurnFailed { message, .. }] if message == "Invalid status code: 403 Forbidden"
    ));
    let assistant = app
        .state()
        .messages
        .iter()
        .find_map(|msg| match msg {
            cli_interaction_model::UiMessage::Assistant(assistant) => Some(assistant),
            _ => None,
        })
        .expect("assistant message created for failed turn");
    assert_eq!(assistant.base.id.as_str(), "msg-assistant-403");
    assert_eq!(assistant.base.parent_id.as_ref().map(|id| id.as_str()), Some("msg-user-403"));
}

#[test]
fn tui_synthesizes_tool_start_for_terminal_only_gateway_event() {
    let endpoint = GatewayEndpoint::new("127.0.0.1", 9);
    let client = GatewayClient::new(endpoint).expect("test gateway client");
    let runtime =
        GatewayUiRuntime::new(client, GatewaySessionSeed::new(PathBuf::from("/workspace")));
    let mut app = V3GatewayApp::new(runtime, TuiState::default());

    let events = app.accept_gateway_event(GatewayChatStreamEvent::Other(json!({
        "type": "chat.tool",
        "step_index": 1,
        "call_id": "terminal-only",
        "name": "terminal",
        "kind": "complete",
        "status": "completed",
        "occurred_ms": 111,
        "payload": {
            "status": "completed",
            "input": {"command": "pwd"},
            "output": "/workspace",
            "exit_code": 0
        }
    })));

    assert!(matches!(
        events.as_slice(),
        [
            V3Event::TurnStarted { .. },
            V3Event::ToolStarted { call_id: started_id, tool, .. },
            V3Event::ToolCompleted { call_id: completed_id, .. }
        ] if started_id == "terminal-only"
            && completed_id == "terminal-only"
            && tool == "terminal"
    ));

    let rendered = app
        .transcript_lines(80, true)
        .into_iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!rendered.contains("missing tool start"));
}

#[test]
fn tui_projects_structured_file_tool_results_as_diff() {
    let result = json!({
        "success": true,
        "content": [{
            "type": "structured_patch",
            "hunks": [
                {
                    "header": "@@ -1 +1 @@",
                    "path": "src/first.rs",
                    "lines": ["-old", "+new"]
                },
                {
                    "header": "@@ -3,0 +4 @@",
                    "path": "src/second.rs",
                    "lines": ["+second"]
                },
                {
                    "header": "@@ -8 +8 @@",
                    "path": "src/first.rs",
                    "lines": ["-before", "+after"]
                },
                {
                    "header": "@@ -1 +1 @@",
                    "lines": ["-ignored", "+ignored"]
                }
            ]
        }]
    });
    let expected = structured_patch_diff(&json!({ "result": result.clone() }))
        .expect("structured patch projects to a file diff");
    assert_eq!(expected.files.len(), 2);
    assert_eq!(expected.files[0].path, "src/first.rs");
    assert_eq!(expected.files[1].path, "src/second.rs");
    assert!(matches!(
        &expected.files[0].change,
        V3FileChange::Update { unified_diff }
            if unified_diff
                == "@@ -1 +1 @@\n-old\n+new\n@@ -8 +8 @@\n-before\n+after\n"
    ));

    for tool in ["file_write", "file_edit", "apply_patch"] {
        let endpoint = GatewayEndpoint::new("127.0.0.1", 9);
        let client = GatewayClient::new(endpoint).expect("test gateway client");
        let runtime =
            GatewayUiRuntime::new(client, GatewaySessionSeed::new(PathBuf::from("/workspace")));
        let mut app = V3GatewayApp::new(runtime, TuiState::default());
        let call_id = format!("call-{tool}");

        let projected = app.accept_gateway_event(GatewayChatStreamEvent::Other(json!({
            "type": "chat.tool",
            "step_index": 1,
            "call_id": call_id,
            "name": tool,
            "kind": "complete",
            "status": "completed",
            "occurred_ms": 111,
            "payload": {
                "status": "completed",
                "output": "updated files",
                "exit_code": 0,
                "result": result
            }
        })));

        assert!(matches!(
            projected.as_slice(),
            [
                V3Event::TurnStarted { .. },
                V3Event::ToolStarted { call_id: started_id, .. },
                V3Event::ToolCompleted { call_id: completed_id, .. },
                V3Event::FileDiff { diff, .. }
            ] if started_id == &call_id && completed_id == &call_id && diff == &expected
        ));
    }
}

#[test]
fn tui_ignores_missing_or_invalid_structured_patch() {
    let payloads = [
        json!({"status": "completed", "output": "missing result"}),
        json!({
            "status": "completed",
            "output": "invalid result",
            "result": {"content": "not an array"}
        }),
        json!({
            "status": "completed",
            "output": "plain result",
            "result": {
                "success": true,
                "content": [{"type": "text", "text": "plain output"}]
            }
        }),
        json!({
            "status": "completed",
            "output": "empty patch",
            "result": {
                "success": true,
                "content": [{"type": "structured_patch", "hunks": []}]
            }
        }),
        json!({
            "status": "completed",
            "output": "pathless patch",
            "result": {
                "success": true,
                "content": [{
                    "type": "structured_patch",
                    "hunks": [{"header": "@@ -1 +1 @@", "lines": ["-old", "+new"]}]
                }]
            }
        }),
        json!({
            "status": "completed",
            "output": "failed result",
            "result": {
                "success": false,
                "content": [{
                    "type": "structured_patch",
                    "hunks": [{
                        "header": "@@ -1 +1 @@",
                        "path": "src/ignored.rs",
                        "lines": ["-old", "+new"]
                    }]
                }]
            }
        }),
    ];

    for (index, payload) in payloads.into_iter().enumerate() {
        assert!(structured_patch_diff(&payload).is_none());
        let endpoint = GatewayEndpoint::new("127.0.0.1", 9);
        let client = GatewayClient::new(endpoint).expect("test gateway client");
        let runtime =
            GatewayUiRuntime::new(client, GatewaySessionSeed::new(PathBuf::from("/workspace")));
        let mut app = V3GatewayApp::new(runtime, TuiState::default());
        let call_id = format!("call-{index}");

        let projected = app.accept_gateway_event(GatewayChatStreamEvent::Other(json!({
            "type": "chat.tool",
            "step_index": 1,
            "call_id": call_id,
            "name": "file_edit",
            "kind": "complete",
            "status": "completed",
            "occurred_ms": 111,
            "payload": payload
        })));

        assert!(matches!(
            projected.as_slice(),
            [
                V3Event::TurnStarted { .. },
                V3Event::ToolStarted { .. },
                V3Event::ToolCompleted { .. }
            ]
        ));
    }
}

#[test]
fn tui_explicit_resume_restores_gateway_session_title_history_and_identity() {
    let snapshot = ChatSession {
        id: "session-restored".to_string(),
        title: "Desktop session title".to_string(),
        messages: vec![
            ChatMessage {
                role: ChatRole::User,
                content: "existing question".to_string(),
                model: None,
                think_timing: Vec::new(),
                processing_timing: None,
            },
            ChatMessage {
                role: ChatRole::Assistant,
                content: "existing answer".to_string(),
                model: Some("token-plan/qwen3.7-plus".to_string()),
                think_timing: Vec::new(),
                processing_timing: None,
            },
        ],
        message_ids: vec![Some("user-1".to_string()), Some("assistant-1".to_string())],
        calls: Vec::new(),
        steps: Vec::new(),
        created_ms: 10,
        updated_ms: 20,
    };
    let (endpoint, requests, server) = gateway_fixture(vec![
        super::session_restore_tests::navigation_info("session-restored", "ordinary", None),
        serde_json::to_value(&snapshot).expect("snapshot JSON"),
        json!(true),
    ]);
    let client = GatewayClient::new(endpoint).expect("test gateway client");
    let runtime = GatewayUiRuntime::new(
        client,
        GatewaySessionSeed::new(PathBuf::from("/workspace"))
            .with_id(Some("initial".to_string()))
            .with_scope(Some("project-scope".to_string())),
    );
    let mut state = TuiState::default();
    state.session.session_id = Some("initial".to_string());
    state.session.scope = Some("project-scope".to_string());
    state.project.workspace_root = Some(PathBuf::from("/workspace"));
    let mut app = V3GatewayApp::new(runtime, state);

    app.resume_session("session-restored").expect("restore selected session");

    assert_eq!(app.state().session.session_id.as_deref(), Some("session-restored"));
    assert_eq!(app.state().session.title, "Desktop session title");
    assert_eq!(app.state().session.scope.as_deref(), Some("project-scope"));
    assert_eq!(app.runtime().session_id(), Some("session-restored"));
    let rendered = app
        .transcript_lines(80, true)
        .into_iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("session:     Desktop session title"));
    assert!(rendered.contains("existing question"));
    assert!(rendered.contains("existing answer"));

    let command = app
        .handle_action(V3Action::Submit { text: "continue".to_string(), attachments: Vec::new() })
        .expect("submit restored session");
    let request = app.request_for_command(&command).expect("gateway request");
    assert_eq!(request.session_id.as_ref().map(AsRef::as_ref), Some("session-restored"));
    app.persist_session_snapshot().expect("persist restored session");

    assert_eq!(
        requests.recv().expect("scoped session source").path,
        "/v1/session/session-restored?directory=%2Fworkspace"
    );
    assert_eq!(
        requests.recv().expect("snapshot request").path,
        "/v1/session/session-restored/ui/without-raw?directory=%2Fworkspace"
    );
    let persisted_after_ms = app.state().session.updated_ms;
    assert!(persisted_after_ms > snapshot.updated_ms);
    let save_request = requests.recv().expect("save request");
    assert_eq!(save_request.path, "/v1/session/session-restored/ui?directory=%2Fworkspace");
    let saved_snapshot: ChatSession =
        serde_json::from_slice(&save_request.body).expect("saved session snapshot");
    assert_eq!(saved_snapshot.updated_ms, persisted_after_ms);
    server.join().expect("gateway fixture");
}

struct GatewayRequest {
    path: String,
    body: Vec<u8>,
}

fn gateway_fixture(
    responses: Vec<serde_json::Value>,
) -> (GatewayEndpoint, mpsc::Receiver<GatewayRequest>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind gateway fixture");
    let port = listener.local_addr().expect("gateway fixture address").port();
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        for body in responses {
            let (mut stream, _) = listener.accept().expect("accept gateway request");
            sender.send(read_request(&mut stream)).expect("record gateway request");
            let body = body.to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).expect("write gateway response");
        }
    });
    (GatewayEndpoint::new("127.0.0.1", port), receiver, handle)
}

fn read_request(stream: &mut TcpStream) -> GatewayRequest {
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
    let path = headers
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .expect("gateway request path")
        .to_string();
    let content_length = headers
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        .unwrap_or_default();
    let body_start = header_end.saturating_add(4);
    while bytes.len().saturating_sub(body_start) < content_length {
        let read = stream.read(&mut buffer).expect("read gateway request body");
        assert!(read > 0, "gateway request closed before body");
        bytes.extend_from_slice(&buffer[..read]);
    }
    GatewayRequest { path, body: bytes[body_start..body_start + content_length].to_vec() }
}

#[test]
fn acp_native_18_default_omitted_explicit_snapshot_preserves_raw_id() {
    let mut state = TuiState::default();
    state.session_options.select_acp_backend(Some("codex".into()));
    state.session_options.acp_model_source =
        vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal;
    state.session_options.effort = cli_interaction_model::ReasoningEffort::High;
    let intent = json!({"backend":"codex","values":[{"address":"model","value":" A / B "}]});
    for expected in [None, Some(intent)] {
        state.session_options.acp_native_selection =
            expected.clone().map(|v| serde_json::from_value(v).unwrap());
        let submission = super::controller::build_prompt_submission(&state, "test").unwrap();
        state.session_options.acp_native_selection = None;
        let body = super::request::gateway_stream_request_from_state(&state, &submission);
        assert_eq!(body.options.unwrap().get("acp_native_selection"), expected.as_ref());
        assert_eq!(body.reasoning_effort, None);
        assert_eq!(body.model, None);
    }
}

#[test]
fn collab_30_question_refresh_and_workflow_route_remain_distinct() {
    let runtime = GatewayUiRuntime::new(
        GatewayClient::new(GatewayEndpoint::new("127.0.0.1", 9)).unwrap(),
        GatewaySessionSeed::new("/workspace".into()).with_id(Some("parent".into())),
    );
    let mut state = TuiState::default();
    state.session.session_id = Some("parent".into());
    let mut app = V3GatewayApp::new(runtime, state);
    let command = app
        .handle_action(V3Action::Submit {
            text: "/workflow:review inspect".into(),
            attachments: vec![],
        })
        .unwrap();
    assert!(
        matches!(command,TuiControllerCommand::Command(super::commands::CommandRoute::StartWorkflowRun{uuid,query}) if uuid=="review" && query=="inspect")
    );
    let mut bridge = GatewayV3Bridge::default();
    bridge.adapt_runtime_event(
        app.state_mut(),
        cli_interaction_model::UiRuntimeEvent::TaskStateChanged {
            session_id: Some("parent".into()),
        },
    );
    assert!(bridge.take_interaction_refresh_requested());
    assert!(!bridge.take_interaction_refresh_requested());
    assert!(!matches!(app.state().status.turn_terminal, UiTurnTerminal::Done { .. }));
}

pub(crate) fn collab_snapshot(status: &str, seq: u64) -> vw_api_session::CollaborationSnapshot {
    serde_json::from_value(json!({
        "parent_session_id":"parent","parent_message_id":"user-1","request_id":"request",
        "run_id":"run","seq":seq,"plan_version":2,"status":status,"created_at_ms":1,
        "updated_at_ms":2,"summary":"","actions":["stop"],"attempts":[
            {"step_id":"review","attempt":1,"version":1,"phase":"review","dependencies":[],
             "agent_key":"Astra","requested_model":"private-model","actual_model":"actual",
             "status":"returned","summary":"Revise","evidence_refs":[],"actions":[]},
            {"step_id":"review","attempt":2,"version":2,"phase":"review","dependencies":[],
             "agent_key":"Astra","status":status,"summary":"","evidence_refs":[],"actions":[]}
        ]
    }))
    .unwrap()
}

#[test]
fn collab_37_restore_by_parent_message_and_ignore_foreign_run() {
    let session: ChatSession = serde_json::from_value(json!({
        "id":"parent","title":"history","message_ids":["user-1","a"],
        "messages":[{"role":"User","content":"request-one"},{"role":"Assistant","content":"reply-one"}]
    })).unwrap();
    let runtime = GatewayUiRuntime::new(
        GatewayClient::new(GatewayEndpoint::new("127.0.0.1", 9)).unwrap(),
        GatewaySessionSeed::new("/workspace".into()).with_id(Some("parent".into())),
    );
    let mut app = V3GatewayApp::new(runtime, TuiState::from_chat_session(&session));
    let snapshot = collab_snapshot("interrupted", 3);
    let mut foreign = snapshot.clone();
    foreign.run.parent_session_id = "other".into();
    foreign.run.run_id = "foreign".into();
    app.restore_collaborations(vec![foreign, snapshot.clone(), snapshot]);
    let text = app.transcript_lines(120, false).iter().map(ToString::to_string).collect::<String>();
    assert!(text.find("request-one").unwrap() < text.find("Returned").unwrap());
    assert!(text.find("v2").unwrap() < text.find("reply-one").unwrap());
    assert_eq!(text.matches("Interrupted").count(), 2);
    assert_eq!(text.matches("actual").count(), 1);
}

#[test]
fn collab_37_report_is_evidence_bound_and_excluded_from_export() {
    let session: ChatSession = serde_json::from_value(json!({
        "id":"parent","title":"history","message_ids":["user-1","report","other"],
        "messages":[{"role":"User","content":"request-one"},
        {"role":"Assistant","content":"visible\n[reasoning]\nhidden"},
        {"role":"Assistant","content":"other answer"}]
    }))
    .unwrap();
    let report = crate::app::transcript::report_lines(&session, &["report".into()]).unwrap();
    assert_eq!(report, ["visible"]);
    let export = crate::app::markdown_export::markdown_with_runs(
        &TuiState::from_chat_session(&session),
        &[("gateway:user-1".into(), collab_snapshot("succeeded", 3))],
    )
    .unwrap();
    assert!(!export.contains("hidden"));
    assert!(!export.contains("private-model"));
    assert!(export.find("request-one").unwrap() < export.find("Returned").unwrap());
    assert!(export.find("Returned").unwrap() < export.find("visible").unwrap());
}

#[test]
fn collab_37_history_queries_only_loaded_parent_turns() {
    let snapshot = collab_snapshot("blocked", 3);
    let mut unrelated = snapshot.run.clone();
    unrelated.parent_message_id = "older".into();
    unrelated.run_id = "other".into();
    let (endpoint, requests, server) = gateway_fixture(vec![
        json!({"runs":[unrelated,snapshot.run],"next_cursor":null}),
        json!(snapshot),
    ]);
    let session: ChatSession = serde_json::from_value(json!({
        "id":"parent","title":"history","message_ids":["user-1"],
        "messages":[{"role":"User","content":"request-one"}]
    }))
    .unwrap();
    let runtime = GatewayUiRuntime::new(
        GatewayClient::new(endpoint).unwrap(),
        GatewaySessionSeed::new("/workspace".into()).with_id(Some("parent".into())),
    );
    let mut app = V3GatewayApp::new(runtime, TuiState::from_chat_session(&session));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        app.poll_collaboration_history();
        if app.transcript_lines(90, false).iter().any(|l| l.to_string().contains("Returned")) {
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        thread::sleep(std::time::Duration::from_millis(10));
    }
    server.join().unwrap();
    assert!(requests.recv().unwrap().path.starts_with("/v1/session/parent/collaborations?"));
    assert!(requests.recv().unwrap().path.starts_with("/v1/session/parent/collaborations/run?"));
}

#[test]
fn collab_42_terminal_rows_keep_order_and_single_line_labels() {
    let mut s = collab_snapshot("running", 3);
    s.attempts[1].awaiting_approval = true;
    s.attempts[1].summary = "\n\u{2028}\x1b[2J{\"type\":\"chat.collaboration\"}".into();
    let rows = crate::bridge::collaboration_rows(&s);
    assert_eq!(rows.len(), 3);
    assert!(rows[1].contains("Returned"));
    assert!(rows[2].contains("Awaiting approval"));
    assert!(!rows[2].chars().any(char::is_control));
    assert!(!rows[2].contains('\u{2028}'));
    s.run.status = vw_api_session::CollaborationStatus::Failed;
    s.run.error = Some(vw_api_session::CollaborationError::ApprovalTimeout);
    assert_eq!(crate::bridge::collaboration_rows(&s).last().unwrap(), "approval_timeout");
}

#![allow(unused_imports, dead_code)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use vw_gateway_client::{GatewayClient, GatewayEndpoint};
use vw_tui::{V3Action, V3ApprovalDecision};

use super::app::{ActiveRunner, RunnerControl, V3GatewayApp};
use super::bridge::GatewayV3Bridge;
use super::commands::{
    SETTINGS_ACCESS_SURFACE, SETTINGS_ACP_OPTIONS_SURFACE, SETTINGS_ACP_SURFACE,
    SETTINGS_EFFORT_SURFACE, SETTINGS_MODEL_SURFACE, SETTINGS_PERMISSION_SURFACE,
    SETTINGS_SOURCE_SURFACE, SETTINGS_SUBAGENT_SURFACE, encode_acp_option_selection,
};
use super::controller::build_prompt_submission;
use super::request::gateway_stream_request_from_state;
use cli_gateway_capabilities::capabilities::load_session_capabilities_blocking;
use cli_gateway_transport::gateway::{GatewaySessionSeed, GatewayUiRuntime};
use cli_interaction_model::settings_panel::{SettingKey, SettingsPanel, SettingsValues};
use cli_interaction_model::{
    AcpBackendOption, DelegateAgentOption, PermissionMode, ReasoningEffort,
    SessionCapabilityMatrix, UiOverlay,
};
use cli_interaction_state::TuiState;

#[test]
fn effort_picker_hides_auto_but_keeps_explicit_none() {
    use cli_interaction_model::session_mode::visible_effort_id;
    let mut caps = SessionCapabilityMatrix::default();
    caps.efforts = vec![ReasoningEffort::Auto, ReasoningEffort::None, ReasoningEffort::High];
    caps.model_efforts.insert("specific".into(), vec![ReasoningEffort::Auto, ReasoningEffort::High]);
    assert_eq!(caps.visible_efforts(None).collect::<Vec<_>>(), [ReasoningEffort::None, ReasoningEffort::High]);
    assert_eq!(caps.visible_efforts(Some("specific")).next(), Some(ReasoningEffort::High));
    assert!(!visible_effort_id("Auto"));
    assert!(!visible_effort_id("default"));
    assert!(visible_effort_id("none"));
}

fn spawn_json_sequence_server(
    responses: Vec<&'static str>,
) -> (u16, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind settings fixture");
    let port = listener.local_addr().expect("settings fixture address").port();
    let server = thread::spawn(move || {
        responses
            .into_iter()
            .map(|body| {
                let (mut stream, _) = listener.accept().expect("accept settings request");
                let mut request = Vec::new();
                let mut buffer = [0_u8; 1024];
                while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                    let read = stream.read(&mut buffer).expect("read settings request");
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..read]);
                }
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).expect("write settings response");
                String::from_utf8(request).expect("settings request should be utf8")
            })
            .collect()
    });
    (port, server)
}

fn runtime_for_port(port: u16) -> GatewayUiRuntime {
    GatewayUiRuntime::new(
        GatewayClient::new(GatewayEndpoint::new("127.0.0.1", port)).expect("gateway client"),
        GatewaySessionSeed::new(PathBuf::from("/tmp/settings-work"))
            .with_id(Some("settings-session".to_string())),
    )
}

#[test]
fn acp_model_selection_uses_gateway_source_without_forwarding_provider_model() {
    use vw_api_acp_model::acp_model_source::AcpModelSource;

    let capabilities = r#"{
        "acp_model_source": "session_model",
        "model_source_capabilities": [
            {"status": "supported", "source": "session_model"},
            {"status": "supported", "source": "cli_local"}
        ],
        "connected": false,
        "options": []
    }"#;
    let (port, server) = spawn_json_sequence_server(vec![capabilities; 3]);
    let mut state = TuiState::default();
    let model = "openai/gpt-5.6".to_owned();
    state.session_options.model = Some(model.clone());
    state.session_capabilities.models.push(model.clone());
    state
        .session_capabilities
        .acp_backends
        .push(AcpBackendOption { key: Some("codex".to_owned()), label: "Codex".to_owned() });
    let mut app = V3GatewayApp::new(runtime_for_port(port), state);
    let mut runner = ActiveRunner::new();

    runner.execute_action(
        &mut app,
        V3Action::Select { surface: SETTINGS_ACP_SURFACE.into(), item_id: "codex".into() },
    );
    for (item_id, source, expected_model) in [
        ("acp-cli-local", AcpModelSource::CliLocal, None),
        (model.as_str(), AcpModelSource::SessionModel, Some(model.as_str())),
    ] {
        runner.execute_action(
            &mut app,
            V3Action::Select { surface: SETTINGS_MODEL_SURFACE.into(), item_id: item_id.into() },
        );
        let submission = build_prompt_submission(app.state(), "hello").expect("build prompt");
        let request = gateway_stream_request_from_state(app.state(), &submission);
        assert_eq!(request.agent.as_deref(), Some("acp-codex"));
        assert_eq!(request.acp_model_source, source);
        assert_eq!(request.model.as_deref(), expected_model);
    }
    let requests = server.join().expect("capabilities fixture");
    assert!(requests.iter().all(|request| request.starts_with("GET /v1/acp-model-source/codex ")));
}

#[test]
fn agents_command_opens_searchable_unified_agents_and_supports_direct_switching() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{buffer::Buffer, layout::Rect};

    let capabilities = r#"{
        "acp_model_source": "session_model",
        "model_source_capabilities": [
            {"status": "supported", "source": "session_model"},
            {"status": "supported", "source": "cli_local"}
        ],
        "connected": false,
        "options": []
    }"#;
    let (port, server) = spawn_json_sequence_server(vec![capabilities]);
    let mut state = TuiState::default();
    state.session_options.model = Some("openai/gpt-5.6".into());
    state.session_capabilities.models.push("openai/gpt-5.6".into());
    state
        .session_capabilities
        .acp_backends
        .push(AcpBackendOption { key: Some("claude".into()), label: "Claude Code".into() });
    state
        .session_capabilities
        .delegate_agents
        .push(DelegateAgentOption {
            key: Some("shiju-butler".into()), label: "识矩管家".into()
        });
    state
        .session_capabilities
        .agent_descriptions
        .insert("shiju-butler".into(), "通过对话管理系统设置".into());

    let mut app = V3GatewayApp::new(runtime_for_port(port), state);
    let mut runner = ActiveRunner::new();

    runner
        .execute_action(&mut app, V3Action::Submit { text: "/agents".into(), attachments: vec![] });
    let area = Rect::new(0, 0, 100, 24);
    let mut buffer = Buffer::empty(area);
    app.widget().render(area, &mut buffer);
    let rendered: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
    assert!(rendered.contains("选择智能体"));
    assert!(rendered.contains("Claude Code (claude)"));
    assert!(rendered.contains("识矩管家 (shiju-butler)"));
    assert!(!rendered.contains("无可用条目"));

    for ch in "claude".chars() {
        let action =
            app.widget_mut().handle_key_event(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        assert_eq!(action, V3Action::None);
    }
    let pick = app.widget_mut().handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    runner.execute_action(&mut app, pick);
    assert_eq!(app.state().session_options.acp_backend.as_deref(), Some("claude"));

    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/agent shiju-butler".into(), attachments: vec![] },
    );
    assert_eq!(app.state().session_options.acp_backend, None);
    assert_eq!(app.state().session_options.delegate_agent.as_deref(), Some("shiju-butler"));

    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/agents default".into(), attachments: vec![] },
    );
    assert_eq!(app.state().session_options.acp_backend, None);
    assert_eq!(app.state().session_options.delegate_agent, None);
    server.join().expect("capabilities fixture");
}

#[test]
fn source_command_switches_model_source_and_surfaces_unsupported_reason() {
    use ratatui::{buffer::Buffer, layout::Rect};
    use vw_api_acp_model::acp_model_source::AcpModelSource;

    let both_supported = r#"{
        "acp_model_source": "session_model",
        "model_source_capabilities": [
            {"status": "supported", "source": "session_model"},
            {"status": "supported", "source": "cli_local"}
        ],
        "connected": false,
        "options": []
    }"#;
    let cli_unsupported = r#"{
        "acp_model_source": "session_model",
        "model_source_capabilities": [
            {"status": "supported", "source": "session_model"},
            {"status": "unsupported", "source": "cli_local", "reason": "unsupported_cli"}
        ],
        "connected": false,
        "options": []
    }"#;
    let (port, server) = spawn_json_sequence_server(vec![both_supported, cli_unsupported]);
    let mut state = TuiState::default();
    state.session_options.model = Some("openai/gpt-5.6".into());
    state.session_capabilities.models.push("openai/gpt-5.6".into());
    state
        .session_capabilities
        .acp_backends
        .push(AcpBackendOption { key: Some("codex".into()), label: "Codex".into() });
    state.session_options.select_acp_backend(Some("codex".into()));

    let mut app = V3GatewayApp::new(runtime_for_port(port), state);
    let mut runner = ActiveRunner::new();

    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/source native".into(), attachments: vec![] },
    );
    assert_eq!(app.state().session_options.acp_model_source, AcpModelSource::CliLocal);
    assert_eq!(
        GatewayV3Bridge::session_display_data(app.runtime(), app.state()).model,
        "codex · 智能体默认"
    );

    runner
        .execute_action(&mut app, V3Action::Submit { text: "/source".into(), attachments: vec![] });
    let area = Rect::new(0, 0, 110, 20);
    let mut buffer = Buffer::empty(area);
    app.widget().render(area, &mut buffer);
    let rendered: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
    assert!(rendered.contains("选择模型来源"));
    assert!(rendered.contains("客户端模型"));
    assert!(rendered.contains("智能体原生模型"));
    assert!(rendered.contains("当前网关平台不支持该 ACP 模型来源"));
    server.join().expect("source capabilities fixture");
}

#[test]
fn acp_native_18_active_category_readback_and_failed_update() {
    let before = r#"{"catalog":{"backend":"codex","options":[{"address":{"config":"custom effort"},"category":"thought_level","name":"强度","kind":{"select":[{"id":"mid","name":"中"},{"id":"high 2","name":"高"}]},"current":"mid","state":"default"}]}}"#;
    let after = r#"{"catalog":{"backend":"codex","options":[{"address":{"config":"custom effort"},"category":"thought_level","name":"强度","kind":{"select":[{"id":"high 2","name":"高"}]},"current":"high 2","state":"confirmed"}]}}"#;
    let (port, server) = spawn_json_sequence_server(vec![before, after, r#"{"failed":"busy"}"#]);
    let mut state = native_state();
    state.session.session_id = Some("settings-session".into());
    let mut app = V3GatewayApp::new(runtime_for_port(port), state);
    let mut runner = ActiveRunner::new();
    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/effort high 2".into(), attachments: vec![] },
    );
    let label = GatewayV3Bridge::session_display_data(app.runtime(), app.state()).model;
    assert!(label.contains("高"));
    runner.execute_action(
        &mut app,
        V3Action::Select {
            surface: SETTINGS_ACP_OPTIONS_SURFACE.into(),
            item_id: "native:null".into(),
        },
    );
    assert_eq!(label, GatewayV3Bridge::session_display_data(app.runtime(), app.state()).model);
    let requests = server.join().unwrap();
    assert!(requests[0].starts_with("GET /v1/session/settings-session/acp-options"));
    assert!(requests[0].contains("native=true"));
    assert!(requests[1].starts_with("PUT "));
}

fn native_state() -> TuiState {
    let mut state = TuiState::default();
    state.session_options.select_acp_backend(Some("codex".into()));
    state.session_options.acp_model_source =
        vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal;
    state
}

#[test]
fn acp_native_18_draft_boolean_no_effort_cancel_and_first_send() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let project = r#"{"project":{"id":"demo","name":"demo","directory":"/tmp/settings-work","display_path":"demo","status":"ready","created_at_ms":1,"updated_at_ms":2,"git":{"is_repo":false,"has_uncommitted_changes":false}}}"#;
    let before = r#"{"catalog":{"backend":"codex","options":[{"address":{"config":"fast mode"},"category":"speed","name":"快速","kind":"boolean","current":true,"state":"confirmed"}]}}"#;
    let after = r#"{"catalog":{"backend":"codex","options":[{"address":{"config":"fast mode"},"category":"speed","name":"快速","kind":"boolean","current":false,"state":"confirmed"}]}}"#;
    let (port, server) = spawn_json_sequence_server(vec![
        project, before, project, before, project, before, project, after,
    ]);
    let runtime = GatewayUiRuntime::new(
        GatewayClient::new(GatewayEndpoint::new("127.0.0.1", port)).unwrap(),
        GatewaySessionSeed::new(PathBuf::from("/tmp/settings-work")),
    );
    let mut app = V3GatewayApp::new(runtime, native_state());
    let mut runner = ActiveRunner::new();
    runner
        .execute_action(&mut app, V3Action::Submit { text: "/effort".into(), attachments: vec![] });
    assert!(app.state().session_options.acp_reasoning_label().is_none());
    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/acp-options".into(), attachments: vec![] },
    );
    let cancel = app.widget_mut().handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    runner.execute_action(&mut app, cancel);
    assert!(app.state().session_options.acp_native_selection.is_none());
    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/acp-options".into(), attachments: vec![] },
    );
    for key in [
        KeyCode::Char('f'),
        KeyCode::Char('a'),
        KeyCode::Char('l'),
        KeyCode::Char('s'),
        KeyCode::Char('e'),
        KeyCode::Enter,
    ] {
        let action = app.widget_mut().handle_key_event(KeyEvent::new(key, KeyModifiers::NONE));
        runner.execute_action(&mut app, action);
    }
    let submission = build_prompt_submission(app.state(), "hello").unwrap();
    let request = gateway_stream_request_from_state(app.state(), &submission);
    assert_eq!(
        request.options.unwrap()["acp_native_selection"]["values"][0],
        serde_json::json!({"address":{"config":"fast mode"},"value":false})
    );
    assert_eq!(
        server.join().unwrap().iter().filter(|r| r.contains("/v1/acp-native-draft")).count(),
        4
    );
}

#[test]
fn acp_native_18_locked_model_replaces_dependent_catalog_and_clears() {
    let initial = r#"{"catalog":{"backend":"codex","options":[
        {"address":{"config":"vendor model"},"category":"model","name":"模型","kind":{"select":[{"id":"A","name":"Alpha"},{"id":" B / 2 ","name":"Beta"}]},"current":"A","state":"default"},
        {"address":{"config":"effort"},"category":"thought_level","name":"思考","kind":{"select":[{"id":"high","name":"High"}]},"current":"high","state":"confirmed"}
    ]}}"#;
    let changed = r#"{"catalog":{"backend":"codex","options":[
        {"address":{"config":"vendor model"},"category":"model","name":"模型","kind":{"select":[{"id":" B / 2 ","name":"Beta"}]},"current":" B / 2 ","state":"confirmed"}
    ]}}"#;
    let cleared = r#"{"catalog":{"backend":"codex","options":[
        {"address":{"config":"vendor model"},"category":"model","name":"模型","kind":{"select":[{"id":"A","name":"Alpha"}]},"current":"A","state":"default"}
    ]}}"#;
    let (port, server) = spawn_json_sequence_server(vec![initial, changed, cleared]);
    let mut state = native_state();
    state.session.session_id = Some("settings-session".into());
    let mut app = V3GatewayApp::new(runtime_for_port(port), state);
    let mut runner = ActiveRunner::new();
    runner
        .execute_action(&mut app, V3Action::Submit { text: "/model".into(), attachments: vec![] });
    let select = |id: &str| V3Action::Select {
        surface: SETTINGS_ACP_OPTIONS_SURFACE.into(),
        item_id: id.into(),
    };
    runner.execute_action(
        &mut app,
        select(r#"native:{"address":{"config":"vendor model"},"value":" B / 2 "}"#),
    );
    let options = &app.state().session_options;
    assert_eq!(options.native_label("model"), Some("Beta"));
    assert!(options.acp_reasoning_label().is_none());
    assert_eq!(options.acp_native_selection.as_ref().unwrap().values.len(), 1);
    runner.execute_action(&mut app, select("native:null"));
    assert!(app.state().session_options.acp_native_selection.is_none());
    assert_eq!(app.state().session_options.native_label("model"), Some("Alpha"));
    assert_eq!(server.join().unwrap().len(), 3);
}

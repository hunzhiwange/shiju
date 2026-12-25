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
        "codex · 智能体模型"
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
fn acp_effort_reads_and_commits_live_acp_session_options_and_echoes_header() {
    let get_options = r#"{
        "acp_model_source": "cli_local",
        "connected": true,
        "options": [{
            "kind": {"kind": "config", "id": "reasoning_effort"},
            "name": "推理强度",
            "current": "medium",
            "choices": [
                {"id": "low", "name": "低"},
                {"id": "medium", "name": "中"},
                {"id": "high", "name": "高"}
            ]
        }]
    }"#;
    let put_confirmed = r#"{
        "acp_model_source": "cli_local",
        "connected": true,
        "options": [{
            "kind": {"kind": "config", "id": "reasoning_effort"},
            "name": "推理强度",
            "current": "high",
            "choices": [
                {"id": "low", "name": "低"},
                {"id": "medium", "name": "中"},
                {"id": "high", "name": "高"}
            ]
        }]
    }"#;
    let (port, server) = spawn_json_sequence_server(vec![get_options, put_confirmed]);
    let mut state = TuiState::default();
    state.session.session_id = Some("settings-session".into());
    state.session_options.select_acp_backend(Some("codex".into()));
    state.session_options.acp_model_source =
        vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal;

    let mut app = V3GatewayApp::new(runtime_for_port(port), state);
    let mut runner = ActiveRunner::new();

    runner
        .execute_action(&mut app, V3Action::Submit { text: "/effort".into(), attachments: vec![] });
    assert_eq!(
        GatewayV3Bridge::session_display_data(app.runtime(), app.state()).model,
        "codex · 智能体模型 · 中"
    );

    runner.execute_action(
        &mut app,
        V3Action::Select {
            surface: SETTINGS_ACP_OPTIONS_SURFACE.into(),
            item_id: encode_acp_option_selection("reasoning_effort", "high"),
        },
    );
    assert_eq!(
        GatewayV3Bridge::session_display_data(app.runtime(), app.state()).model,
        "codex · 智能体模型 · 高"
    );

    let requests = server.join().expect("acp options fixture");
    assert!(requests[0].starts_with("GET /v1/session/settings-session/acp-options"));
    assert!(requests[1].starts_with("PUT /v1/session/settings-session/acp-options"));
}

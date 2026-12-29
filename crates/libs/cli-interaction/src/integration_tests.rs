use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use vw_gateway_client::{GatewayClient, GatewayEndpoint};
use vw_tui::{V3Action, V3ApprovalDecision};

use super::app::{ActiveRunner, V3GatewayApp};
use super::commands::{
    CommandRoute, command_palette_items_with_integrations, route_slash_submission,
};
use super::controller::TuiControllerCommand;
use cli_interaction_model::integration::{IntegrationItem, IntegrationKind};
use cli_interaction_model::{UiConfirmIntent, UiOverlay};
use cli_gateway_transport::gateway::{GatewaySessionSeed, GatewayUiRuntime};
use cli_gateway_capabilities::integrations::{delete_integration_blocking, load_integrations_blocking};
use cli_interaction_state::TuiState;

fn runtime(port: u16, root: PathBuf) -> GatewayUiRuntime {
    GatewayUiRuntime::new(
        GatewayClient::new(GatewayEndpoint::new("127.0.0.1", port)).expect("client"),
        GatewaySessionSeed::new(root).with_id(Some("integration-session".to_string())),
    )
}

fn integration_fixture() -> (u16, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("fixture");
    let port = listener.local_addr().expect("address").port();
    let handle = thread::spawn(move || {
        let mut paths = Vec::new();
        for _ in 0..3 {
            let (mut stream, _) = listener.accept().expect("accept");
            let request = read_request(&mut stream);
            let path = request
                .lines()
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .nth(1)
                .unwrap_or_default();
            paths.push(path.to_string());
            let body = match path {
                path if path.starts_with("/v1/skills") => {
                    r#"[
                    {"id":"review","title":"Project Review","description":"project copy","kind":"local","resource_count":1,"installed":true,"enabled":true,"source":"project"},
                    {"id":"review","title":"Built-in Review","description":"built-in copy","kind":"built-in","resource_count":1,"installed":true,"enabled":true,"source":"built-in"}
                ]"#
                }
                "/v1/plugins" => {
                    r#"[{"id":"demo","display_name":"Demo","version":"1.0","description":"plugin","enabled":true,"component_count":2}]"#
                }
                "/v1/mcp/inspect" => {
                    r#"{"servers":[{"name":"docs","transport":"http","enabled":true,"required":false,"connection_status":"connected","tool_count":1,"resource_count":2}]}"#
                }
                _ => "{}",
            };
            write_json(&mut stream, body);
        }
        paths
    });
    (port, handle)
}

#[test]
fn dynamic_integration_catalog_merges_healthy_sources() {
    let temp = tempfile::tempdir().expect("workspace");
    let (port, server) = integration_fixture();
    let loaded = load_integrations_blocking(&runtime(port, temp.path().to_path_buf()));

    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert_eq!(loaded.items.len(), 3);
    let skill = loaded
        .items
        .iter()
        .find(|item| item.kind == IntegrationKind::Skill)
        .expect("deduplicated skill");
    assert_eq!(skill.title, "Project Review");
    assert_eq!(skill.source, "project");
    let commands = command_palette_items_with_integrations(&loaded.items);
    assert!(commands.iter().any(|item| item.label == "/skill:review"));
    assert_eq!(
        route_slash_submission("/skill:review inspect safely").expect("route"),
        Some(CommandRoute::ExpandIntegrationPrompt {
            kind: IntegrationKind::Skill,
            id: "review".to_string(),
            arguments: "inspect safely".to_string(),
        })
    );
    let paths = server.join().expect("server");
    assert_eq!(paths.len(), 3);
}

#[test]
fn integration_actions_use_stable_ids_and_confirmation() {
    let temp = tempfile::tempdir().expect("workspace");
    let item = plugin_item("demo-plugin");
    let app_runtime = runtime(9, temp.path().to_path_buf());
    let mut state = TuiState::default();
    state.project.workspace_root = Some(temp.path().to_path_buf());
    state.integration_catalog = vec![item.clone()];
    let mut app = V3GatewayApp::new(app_runtime, state);

    app.open_integration_delete_confirmation(IntegrationKind::Plugin, "demo-plugin");
    let UiOverlay::Confirm(confirm) = app.state().overlays.active().expect("confirmation") else {
        panic!("expected typed confirmation");
    };
    assert!(confirm.destructive);
    assert_eq!(
        confirm.intent,
        UiConfirmIntent::IntegrationDelete {
            kind: IntegrationKind::Plugin,
            id: "demo-plugin".to_string(),
        }
    );
    let cancel = app
        .handle_action(V3Action::ResolveApproval {
            request_id: confirm.request_id.clone(),
            decision: V3ApprovalDecision::Cancel,
        })
        .expect("cancel route");
    assert!(matches!(
        cancel,
        TuiControllerCommand::Overlay(super::controller::TuiOverlayCommand::ConfirmDecision {
            confirmed: false,
            ..
        })
    ));

    let listener = TcpListener::bind("127.0.0.1:0").expect("delete fixture");
    let port = listener.local_addr().expect("address").port();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept delete");
        let request = read_request(&mut stream);
        write_json(&mut stream, r#"{"path":"/plugins/demo-plugin"}"#);
        request
    });
    delete_integration_blocking(&runtime(port, temp.path().to_path_buf()), &item)
        .expect("delete stable plugin");
    let request = server.join().expect("delete server");
    assert!(request.starts_with("POST /v1/plugins/delete "));
    assert!(request.contains(r#""plugin_id":"demo-plugin""#));
}

#[test]
fn hook_catalog_failure_isolated_from_existing_integrations() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("hook failure fixture");
    let port = listener.local_addr().expect("hook failure address").port();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept failed hooks request");
        let request = read_request(&mut stream);
        let body = r#"{"error":"token=must-not-leak"}"#;
        write!(
            stream,
            "HTTP/1.1 500 Internal Server Error\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
        .expect("write hook failure");
        request
    });
    let temp = tempfile::tempdir().expect("workspace");
    let existing = plugin_item("existing-plugin");
    let mut state = TuiState::default();
    state.session.session_id = Some("integration-session".to_string());
    state.integration_catalog = vec![existing.clone()];
    let mut app = V3GatewayApp::new(runtime(port, temp.path().to_path_buf()), state);
    let mut runner = ActiveRunner::new_with_editor(std::sync::Arc::new(|_| Ok(None)));

    runner.execute_action(
        &mut app,
        V3Action::Submit { text: "/hooks".to_string(), attachments: Vec::new() },
    );
    server.join().expect("join hook failure fixture");
    drain_until(&mut runner, &mut app, |_, app| {
        transcript_text(app).contains("failed to load Hook catalog")
    });

    assert_eq!(app.state().integration_catalog, vec![existing]);
    assert!(!transcript_text(&app).contains("must-not-leak"));
}

#[test]
fn hook_mutations_require_catalog_membership_and_confirmation() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("hook mutation fixture");
    let port = listener.local_addr().expect("hook mutation address").port();
    let (request_sender, request_receiver) = mpsc::channel();
    let server = thread::spawn(move || {
        let mut requests = Vec::new();
        for response in [
            r#"[{"plugin_id":"safe-plugin","event":"session.start","command":"ignored","args":[],"working_dir":"/workspace","mode":"blocking","hook_hash":"abc123","trusted":false}]"#,
            r#"{"plugin_id":"safe-plugin","hook_hash":"abc123","trusted":true}"#,
            r#"[{"plugin_id":"safe-plugin","event":"session.start","command":"ignored","args":[],"working_dir":"/workspace","mode":"blocking","hook_hash":"abc123","trusted":true}]"#,
            r#"[]"#,
        ] {
            let (mut stream, _) = listener.accept().expect("accept hook mutation request");
            let request = read_request(&mut stream);
            requests.push(request.clone());
            request_sender.send(request).expect("record hook mutation request");
            write_json(&mut stream, response);
        }
        requests
    });
    let temp = tempfile::tempdir().expect("workspace");
    let mut app = V3GatewayApp::new(runtime(port, temp.path().to_path_buf()), TuiState::default());
    let mut runner = ActiveRunner::new_with_editor(std::sync::Arc::new(|_| Ok(None)));

    runner.execute_action(&mut app, submit("/hooks"));
    request_receiver.recv_timeout(Duration::from_secs(2)).expect("initial Hook catalog");
    drain_until(&mut runner, &mut app, |runner, _| {
        runner.hook_catalog_contains("safe-plugin", "abc123", false)
    });

    runner.execute_action(&mut app, submit("/hooks trust outside abc123"));
    assert!(!matches!(app.state().overlays.active(), Some(UiOverlay::Confirm(_))));

    runner.execute_action(&mut app, submit("/hooks trust safe-plugin abc123"));
    let UiOverlay::Confirm(cancel_confirmation) =
        app.state().overlays.active().expect("Hook confirmation")
    else {
        panic!("expected Hook confirmation");
    };
    assert!(cancel_confirmation.body.contains("safe-plugin"));
    assert!(cancel_confirmation.body.contains("abc123"));
    assert_eq!(
        cancel_confirmation.intent,
        UiConfirmIntent::HookMutation {
            plugin_id: "safe-plugin".to_string(),
            hook_hash: "abc123".to_string(),
            trusted: true,
        }
    );
    let cancel_request_id = cancel_confirmation.request_id.clone();
    runner.execute_action(
        &mut app,
        V3Action::ResolveApproval {
            request_id: cancel_request_id,
            decision: V3ApprovalDecision::Cancel,
        },
    );
    assert!(request_receiver.recv_timeout(Duration::from_millis(100)).is_err());

    runner.execute_action(&mut app, submit("/hooks trust safe-plugin abc123"));
    let UiOverlay::Confirm(confirm) = app.state().overlays.active().expect("Hook confirmation")
    else {
        panic!("expected Hook confirmation");
    };
    let confirm_request_id = confirm.request_id.clone();
    runner.execute_action(
        &mut app,
        V3Action::ResolveApproval {
            request_id: confirm_request_id,
            decision: V3ApprovalDecision::Allow,
        },
    );
    for _ in 0..3 {
        request_receiver.recv_timeout(Duration::from_secs(2)).expect("mutation refresh request");
    }
    drain_until(&mut runner, &mut app, |runner, _| {
        runner.hook_catalog_contains("safe-plugin", "abc123", true)
    });

    let requests = server.join().expect("join hook mutation fixture");
    assert!(requests[0].starts_with("GET /v1/hooks "));
    assert!(requests[1].starts_with("POST /v1/hooks/trust "));
    assert!(requests[1].contains(r#"{"plugin_id":"safe-plugin","hook_hash":"abc123"}"#));
    assert!(requests[2].starts_with("GET /v1/hooks "));
    assert!(requests[3].starts_with("GET /v1/hooks/audit "));
}

#[test]
fn hook_mutation_refreshes_only_after_gateway_success() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("failed hook mutation fixture");
    let port = listener.local_addr().expect("failed hook mutation address").port();
    let (request_sender, request_receiver) = mpsc::channel();
    let server = thread::spawn(move || {
        let (mut catalog_stream, _) = listener.accept().expect("accept Hook catalog");
        let catalog_request = read_request(&mut catalog_stream);
        request_sender.send(catalog_request.clone()).expect("record Hook catalog");
        write_json(
            &mut catalog_stream,
            r#"[{"plugin_id":"safe-plugin","event":"session.start","command":"ignored","args":[],"working_dir":"/workspace","mode":"blocking","hook_hash":"abc123","trusted":true}]"#,
        );

        let (mut mutation_stream, _) = listener.accept().expect("accept failed Hook mutation");
        let mutation_request = read_request(&mut mutation_stream);
        request_sender.send(mutation_request.clone()).expect("record failed Hook mutation");
        let body = r#"{"error":"token=must-not-leak"}"#;
        write!(
            mutation_stream,
            "HTTP/1.1 500 Internal Server Error\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
        .expect("write failed Hook mutation");
        (catalog_request, mutation_request)
    });
    let temp = tempfile::tempdir().expect("workspace");
    let mut app = V3GatewayApp::new(runtime(port, temp.path().to_path_buf()), TuiState::default());
    let mut runner = ActiveRunner::new_with_editor(std::sync::Arc::new(|_| Ok(None)));

    runner.execute_action(&mut app, submit("/hooks"));
    request_receiver.recv_timeout(Duration::from_secs(2)).expect("initial Hook catalog");
    drain_until(&mut runner, &mut app, |runner, _| {
        runner.hook_catalog_contains("safe-plugin", "abc123", true)
    });
    runner.execute_action(&mut app, submit("/hooks revoke safe-plugin abc123"));
    let UiOverlay::Confirm(confirm) = app.state().overlays.active().expect("Hook confirmation")
    else {
        panic!("expected Hook confirmation");
    };
    let confirm_request_id = confirm.request_id.clone();
    runner.execute_action(
        &mut app,
        V3Action::ResolveApproval {
            request_id: confirm_request_id,
            decision: V3ApprovalDecision::Allow,
        },
    );
    request_receiver.recv_timeout(Duration::from_secs(2)).expect("failed Hook POST");
    drain_until(&mut runner, &mut app, |runner, app| {
        !runner.hook_mutation_in_flight()
            && transcript_text(app).contains("failed to revoke Hook")
    });
    assert!(!transcript_text(&app).contains("must-not-leak"));
    assert!(runner.hook_catalog_contains("safe-plugin", "abc123", true));
    assert!(request_receiver.recv_timeout(Duration::from_millis(100)).is_err());

    let (catalog_request, mutation_request) = server.join().expect("join failed Hook fixture");
    assert!(catalog_request.starts_with("GET /v1/hooks "));
    assert!(mutation_request.starts_with("POST /v1/hooks/revoke "));
    assert!(mutation_request.contains(r#"{"plugin_id":"safe-plugin","hook_hash":"abc123"}"#));
}

fn plugin_item(id: &str) -> IntegrationItem {
    IntegrationItem {
        kind: IntegrationKind::Plugin,
        id: id.to_string(),
        title: "Demo".to_string(),
        detail: "plugin".to_string(),
        source: "gateway:plugin".to_string(),
        enabled: true,
        can_toggle: true,
        can_delete: true,
        prompt_prefix: None,
        actions: Vec::new(),
    }
}

fn submit(text: &str) -> V3Action {
    V3Action::Submit { text: text.to_string(), attachments: Vec::new() }
}

fn transcript_text(app: &V3GatewayApp) -> String {
    app.widget()
        .transcript_lines(240, false)
        .into_iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

fn drain_until(
    runner: &mut ActiveRunner,
    app: &mut V3GatewayApp,
    done: impl Fn(&ActiveRunner, &V3GatewayApp) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while !done(runner, app) {
        assert!(Instant::now() < deadline, "timed out draining Hook operation");
        runner.drain(app);
        thread::sleep(Duration::from_millis(10));
    }
}

fn read_request(stream: &mut std::net::TcpStream) -> String {
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 2048];
    loop {
        let read = stream.read(&mut buffer).expect("read request");
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..read]);
        if let Some(header_end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&bytes[..header_end + 4]);
            let content_length = headers
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(str::trim)
                        .and_then(|value| value.parse::<usize>().ok())
                })
                .unwrap_or_default();
            if bytes.len() >= header_end + 4 + content_length {
                break;
            }
        }
    }
    String::from_utf8(bytes).expect("utf8 request")
}

fn write_json(stream: &mut std::net::TcpStream, body: &str) {
    let response = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).expect("write response");
}

#[test]
fn collab_43_keyboard_keeps_plain_input_local_and_opens_read_only_history() {
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
    let temp = tempfile::tempdir().unwrap();
    let mut state = TuiState::default();
    state.session.session_id = Some("parent".into());
    let mut app = V3GatewayApp::new(runtime(9, temp.path().into()), state);
    let mut runner = ActiveRunner::new();
    let mut view = session_ui_types::CollaborationView::default();
    view.apply_snapshot(crate::bridge_tests::collab_snapshot("succeeded", 4));
    app.project_collaboration(&view);
    let key = |code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
    for event in [Event::Paste("普通 草稿".into()), key(KeyCode::F(6)), key(KeyCode::Enter)] {
        super::app::apply_ready_terminal_events(&mut app, &mut runner, event, || Ok(None)).unwrap();
    }
    assert!(runner.has_transcript_pager());
    super::app::apply_ready_terminal_events(&mut app, &mut runner, key(KeyCode::Esc), || Ok(None))
        .unwrap();
    assert!(!runner.has_transcript_pager());
    assert!(!runner.has_active_stream());
    assert_eq!(app.widget().draft(), "普通 草稿");
}

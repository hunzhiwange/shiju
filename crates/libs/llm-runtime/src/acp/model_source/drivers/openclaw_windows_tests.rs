use super::super::{capabilities, source_protocol};
use super::{AcpModelSource, McpServer, project_mcp};
use crate::acp::options::ParsedAcpOptions;
use acp_types::{AcpSessionOptions, PermissionMode};
use agent_client_protocol::McpServerStdio;
use model_protocols::{ModelProtocol, ProtocolAuthentication};
use model_transport::routing_selection::{Execution, select_api};
use model_types::ApiInfo;
use provider_protocol_routes::RouteCapability::{Streaming, Text, Tools};
use provider_protocol_routes::RouteRejection;
use vw_api_acp_model::acp_model_source::{AcpModelSourceCapability, AcpModelSourceRejectionReason};

#[test]
fn windows_openclaw_bound_protocol_accepts_chat_and_rejects_responses() {
    let chat = ApiInfo {
        id: "fixture-openclaw-model".into(),
        url: "http://127.0.0.1:3210/v1".into(),
        adapter: "openai-compatible".into(),
        protocols: None,
    };
    let required = [Text, Streaming, Tools];
    let source = source_protocol("openclaw", &chat).unwrap();
    assert_eq!(source, ModelProtocol::Chat);
    let route =
        select_api(&chat, "openai-compatible", source, &required, &required, &[], Execution::Relay)
            .unwrap();
    assert_eq!(route.endpoint.protocol, ModelProtocol::Chat);
    assert_eq!(route.endpoint.url, "http://127.0.0.1:3210/v1/chat/completions");
    assert_eq!(route.endpoint.authentication, ProtocolAuthentication::Bearer {});

    let responses = ApiInfo {
        id: "gpt-6.1-sol".into(),
        url: "http://127.0.0.1:3210/backend-api/codex/responses".into(),
        adapter: "openai-responses".into(),
        protocols: None,
    };
    let source = source_protocol("openclaw", &responses).unwrap();
    assert_eq!(source, ModelProtocol::Chat);
    let rejection =
        select_api(&responses, "openai", source, &required, &required, &[], Execution::Relay)
            .unwrap_err();
    assert_eq!(rejection.reasons, [RouteRejection::ConversionUnavailable]);
}

#[test]
fn windows_openclaw_model_sources_require_a_reviewed_artifact() {
    let agent = "openclaw";
    let expected = "当前 Windows 架构暂无受审 ACP 托管制品";
    assert_eq!(
        acp_agent_registry::builtin_agent_install_unavailable_reason(agent).as_deref(),
        Some(expected)
    );
    assert!(acp_agent_registry::reviewed_agent_command(agent).unwrap().is_none());

    let available = capabilities(agent);
    let args = ["acp".into()];
    for (source, session_model) in
        [(AcpModelSource::SessionModel, true), (AcpModelSource::CliLocal, false)]
    {
        assert!(available.contains(&AcpModelSourceCapability::Unsupported {
            source,
            reason: AcpModelSourceRejectionReason::UnsupportedCli,
        }));
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch(
                agent,
                "openclaw.exe",
                &args,
                session_model
            )
            .unwrap_err(),
            expected
        );
    }
}

#[test]
fn windows_openclaw_native_mcp_rejects_unenforceable_tool_allowlists() {
    const COMMAND: &str = r"C:\fixture\mcp.exe";
    let mut options = ParsedAcpOptions::<()> {
        full_access: true,
        mcp_servers: vec![McpServer::Stdio(McpServerStdio::new("fixture", COMMAND))],
        ..Default::default()
    };
    let source = AcpModelSource::SessionModel;
    let projected = project_mcp(&options, source).unwrap();
    assert_eq!(projected["fixture"]["command"], COMMAND);

    for allowed_tools in [vec![], vec!["fixture__read".into()]] {
        options.session_options =
            Some(AcpSessionOptions { allowed_tools: Some(allowed_tools), ..Default::default() });
        let error = project_mcp(&options, source).unwrap_err();
        assert!(error.to_string().contains("session tool allowlist"));
    }

    options.session_options = None;
    options.full_access = false;
    options.permission_mode = Some(PermissionMode::ApproveReads);
    assert!(project_mcp(&options, source).is_err());

    options.full_access = true;
    options.permission_mode = None;
    assert!(project_mcp(&options, AcpModelSource::CliLocal).is_err());
}

fn state_identity() -> model_transport::RelayIdentity {
    model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "fixture-project".into(),
        session: "fixture-session".into(),
        provider: "fixture-provider".into(),
        model: "fixture-model".into(),
        generation: 0,
    }
}

fn private_state_root() -> config_runtime_paths::windows_private_dir::PrivateTempDir {
    let parent = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    config_runtime_paths::windows_private_dir::PrivateTempDir::new_in(
        &parent,
        "shiju-openclaw-state-test-",
    )
    .unwrap()
}

#[test]
fn windows_openclaw_state_reuses_history_across_model_generations() {
    let root = private_state_root();
    let mut identity = state_identity();
    let state = super::state_directory_for_identity(root.path(), &identity).unwrap();
    let marker = state.join("history");
    std::fs::write(&marker, b"fixture-history").unwrap();
    identity.provider = "next-provider".into();
    identity.model = "next-model".into();
    identity.generation = 1;
    assert_eq!(super::state_directory_for_identity(root.path(), &identity).unwrap(), state);
    assert_eq!(std::fs::read(marker).unwrap(), b"fixture-history");

    identity.session = "other-session".into();
    assert_ne!(super::state_directory_for_identity(root.path(), &identity).unwrap(), state);
    identity = state_identity();
    identity.project = "other-project".into();
    assert_ne!(super::state_directory_for_identity(root.path(), &identity).unwrap(), state);
    identity = state_identity();
    identity.tenant = vw_api_transport::TenantScope::new("fixture-platform", "other-company").unwrap();
    assert_ne!(super::state_directory_for_identity(root.path(), &identity).unwrap(), state);
}

#[test]
fn windows_openclaw_state_rejects_inherited_acl_without_repairing_or_creating_children() {
    let root = private_state_root();
    let namespace = root.path().join("acp-openclaw-state");
    // Ordinary creation inherits ACEs; the private boundary requires a protected DACL.
    std::fs::create_dir(&namespace).unwrap();
    let marker = namespace.join("marker");
    std::fs::write(&marker, b"unchanged").unwrap();
    assert!(super::state_directory_for_identity(root.path(), &state_identity()).is_err());
    assert_eq!(std::fs::read(marker).unwrap(), b"unchanged");
    assert_eq!(std::fs::read_dir(namespace).unwrap().count(), 1);
}

#[test]
fn windows_openclaw_state_rejects_unverified_root_and_non_directory_leaf() {
    let root = private_state_root();
    let inherited = root.path().join("inherited");
    std::fs::create_dir(&inherited).unwrap();
    assert!(super::state_directory_for_identity(&inherited, &state_identity()).is_err());
    assert_eq!(std::fs::read_dir(inherited).unwrap().count(), 0);

    let identity = state_identity();
    let state = super::state_directory_for_identity(root.path(), &identity).unwrap();
    std::fs::remove_dir(&state).unwrap();
    std::fs::write(&state, b"unchanged").unwrap();
    assert!(super::state_directory_for_identity(root.path(), &identity).is_err());
    assert_eq!(std::fs::read(state).unwrap(), b"unchanged");
}

#[test]
fn windows_openclaw_state_rejects_junction_without_writing_to_its_target() {
    let root = private_state_root();
    let target = private_state_root();
    let junction = root.path().join("acp-openclaw-state");
    let powershell = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let output = std::process::Command::new(powershell)
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
        .arg("$ErrorActionPreference = 'Stop'; New-Item -ItemType Junction -Path $env:SHIJU_TEST_PRIVATE_PATH -Target $env:SHIJU_TEST_PRIVATE_TARGET | Out-Null")
        .env("SHIJU_TEST_PRIVATE_PATH", &junction)
        .env("SHIJU_TEST_PRIVATE_TARGET", target.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "failed to create junction fixture: {}", output.status);
    assert!(super::state_directory_for_identity(root.path(), &state_identity()).is_err());
    assert_eq!(std::fs::read_dir(target.path()).unwrap().count(), 0);
    std::fs::remove_dir(junction).unwrap();
}

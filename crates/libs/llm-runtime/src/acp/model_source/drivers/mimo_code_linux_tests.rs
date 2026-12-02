use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_mimo_code_separates_native_and_managed_model_sources() {
    assert!(acp_agent_registry::linux_native_only("mimo-code"));
    assert!(super::super::linux_driver("mimo-code").is_none());
    assert_eq!(
        super::super::capabilities("mimo-code"),
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
    assert!(model_source::validate_linux_session_model_target("mimo-code").is_err());
}

#[test]
fn acp_linux_mimo_code_direct_configuration_rejects_before_writing_launch_material() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "/unreviewed/mimo".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:mimo-linux".into(),
        provider: "openai".into(),
        model: "selected-model".into(),
        generation: 0,
    };
    let mut profile = super::AcpLaunchProfile::new(&config, identity).unwrap();
    profile.model_supports_tool_call = true;
    let original_env = profile.config().env.clone();
    let expected = "Managed MiMo Code requires reviewed Linux process and MCP sandboxing";
    let error = super::configure(&mut profile, "http://127.0.0.1:12345", "/workspace")
        .unwrap_err();
    assert_eq!(error.to_string(), expected);

    let mut mcp = serde_json::Map::new();
    mcp.insert("fixture".into(), serde_json::json!({"type": "remote"}));
    let error = super::configure_with_mcp(
        &mut profile,
        "http://127.0.0.1:12345",
        "/workspace",
        mcp,
        &["fixture_tool".into()],
    )
    .unwrap_err();
    assert_eq!(error.to_string(), expected);
    assert_eq!(profile.config().env, original_env);
    assert_eq!(profile.config().command, config.command);
    assert_eq!(profile.config().args, config.args);
    assert!(profile.session_model_id.is_none());
    assert_eq!(std::fs::read_dir(profile.directory()).unwrap().count(), 0);
}

#[test]
fn acp_linux_mimo_code_responses_model_keeps_chat_client_protocol() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    };
    assert_eq!(
        super::super::source_protocol("mimo-code", &api).unwrap(),
        model_protocols::ModelProtocol::Chat
    );
}

#[test]
fn acp_linux_mimo_code_requires_native_grant_and_rejects_selected_mounts() {
    assert!(acp_client::AcpClient::ensure_desktop_native_access("mimo-code", false).is_err());
    assert!(acp_client::AcpClient::ensure_desktop_native_access("mimo-code", true).is_ok());
    assert!(skill_mounts::validate("mimo-code", false).is_ok());
    assert!(skill_mounts::validate("mimo-code", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("mimo-code", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("mimo-code", source, true).is_err());
    }
}

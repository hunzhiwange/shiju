use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

const AGENT: &str = "corust-agent";

#[test]
fn acp_linux_corust_agent_keeps_chat_wire_for_both_upstream_protocols() {
    for (adapter, path) in [
        ("openai-compatible", "chat/completions"),
        ("openai-responses", "responses"),
    ] {
        let api = model_types::ApiInfo {
            id: "corust-fixture".into(),
            url: format!("https://example.invalid/v1/{path}"),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(
            super::super::source_protocol(AGENT, &api).unwrap(),
            model_protocols::ModelProtocol::Chat
        );
    }
}

#[test]
fn acp_linux_corust_agent_keeps_native_and_private_model_contracts_separate() {
    let capabilities = super::super::capabilities(AGENT);
    assert!(capabilities.contains(&AcpModelSourceCapability::Supported {
        source: AcpModelSource::CliLocal,
    }));
    assert!(capabilities.contains(&AcpModelSourceCapability::Unsupported {
        source: AcpModelSource::SessionModel,
        reason: AcpModelSourceRejectionReason::UnsupportedCli,
    }));
    let error = crate::acp::model_source::validate_linux_session_model_target(AGENT).unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
}

#[test]
fn acp_linux_corust_agent_rejects_private_relay_before_writing_configuration() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "corust-agent-acp".into(),
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:corust-agent".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    let mut profile = super::AcpLaunchProfile::new(&config, identity).unwrap();
    let launch_directory = profile.directory().to_path_buf();
    let original_environment = profile.config().env.clone();

    let error = super::configure(&mut profile, "http://127.0.0.1:12345/", "/workspace")
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "Corust session_model requires Linux isolation for its native and MCP processes"
    );
    assert!(!profile.directory().join("corust").exists());
    assert!(!profile.directory().join("corust-launch.json").exists());
    assert!(!profile.config().env.contains_key("SHIJU_CORUST_LAUNCH"));
    assert_eq!(profile.config().command, config.command);
    assert_eq!(profile.config().args, config.args);
    assert_eq!(profile.config().env, original_environment);
    assert_eq!(std::fs::read_dir(&launch_directory).unwrap().count(), 0);
    assert!(profile.session_model_id.is_none());
    drop(profile);
    assert!(!launch_directory.exists());
}

#[test]
fn acp_linux_corust_agent_rejects_explicit_skill_and_mcp_mounts() {
    assert!(crate::acp::skill_mounts::validate(AGENT, false).is_ok());
    assert!(crate::acp::skill_mounts::validate(AGENT, true).is_err());
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(crate::acp::request::validate_linux_session_mcp(AGENT, source, false).is_ok());
        assert!(crate::acp::request::validate_linux_session_mcp(AGENT, source, true).is_err());
    }
}

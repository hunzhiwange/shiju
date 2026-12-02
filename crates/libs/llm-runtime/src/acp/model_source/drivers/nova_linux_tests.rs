use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_nova_candidate_is_not_a_reviewed_host_entry() {
    assert!(acp_agent_registry::reviewed_agent_command("nova").unwrap().is_none());
    assert!(acp_agent_registry::verify_reviewed_agent_executable("nova", "/usr/bin/nova").is_err());
    assert_eq!(
        super::super::capabilities("nova"),
        [
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
    let error =
        super::super::super::verify_session_model_launch("nova", "/usr/bin/nova", &["acp".into()])
            .unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
}

#[test]
fn acp_linux_nova_selection_rejects_session_model_and_preserves_cli_local() {
    use crate::acp::source_selection::validate_source_capability;

    assert!(super::super::linux_driver("nova").is_none());
    let capabilities = super::super::capabilities("nova");
    assert_eq!(
        validate_source_capability(&capabilities, Source::SessionModel),
        Err(Reason::UnsupportedCli)
    );
    assert_eq!(validate_source_capability(&capabilities, Source::CliLocal), Ok(()));
}

#[test]
fn acp_linux_nova_keeps_messages_protocol_for_native_and_responses_models() {
    for (id, adapter, url) in [
        ("fixture-nova-messages", "anthropic", "https://example.invalid/v1/messages"),
        ("gpt-6.1-sol", "openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api = model_types::ApiInfo {
            id: id.into(),
            adapter: adapter.into(),
            url: url.into(),
            protocols: None,
        };
        assert_eq!(
            super::super::source_protocol("nova", &api).unwrap(),
            model_protocols::ModelProtocol::Messages
        );
    }
}

#[test]
fn acp_linux_nova_unreviewed_entry_writes_no_model_configuration() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "/unreviewed/nova".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:nova-linux".into(),
        provider: "provider".into(),
        model: "selected-model".into(),
        generation: 0,
    };
    let mut profile = super::AcpLaunchProfile::new(&config, identity).unwrap();
    profile.model_supports_tool_call = true;
    let environment = profile.config().env.clone();

    let error = super::configure(&mut profile, "http://127.0.0.1:12345/").unwrap_err();

    assert_eq!(error.to_string(), "No matching reviewed host ACP executable for this Linux target");
    assert_eq!(profile.config().command, config.command);
    assert_eq!(profile.config().args, config.args);
    assert_eq!(profile.config().env, environment);
    assert!(profile.session_model_id.is_none());
    assert_eq!(std::fs::read_dir(profile.directory()).unwrap().count(), 0);
}

use super::{AcpLaunchProfile, configure};
use crate::acp::source_selection::validate_source_capability;
use model_protocols::{ModelProtocol, ProtocolAuthentication};
use model_transport::routing_selection::{Execution, select_api};
use provider_protocol_routes::{
    RouteCapability::{Streaming, Text, Tools},
    RouteRejection,
};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_junie_keeps_both_model_sources_gated() {
    assert_eq!(
        super::super::capabilities("junie"),
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Unsupported { source: Source::CliLocal, reason: Reason::UnsupportedCli },
        ]
    );
    let capabilities = super::super::capabilities("junie");
    assert_eq!(acp_agent_registry::windows_acp_model_sources("junie"), (false, false));
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert_eq!(validate_source_capability(&capabilities, source), Err(Reason::UnsupportedCli));
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch(
                "junie",
                "junie.exe",
                &["--acp=true".into()],
                session_model,
            )
            .unwrap_err(),
            "Windows ACP has no reviewed launch for the selected model source"
        );
    }
}

#[test]
fn windows_junie_responses_model_keeps_chat_client_protocol() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    };
    assert_eq!(
        super::super::source_protocol("junie", &api).unwrap(),
        model_protocols::ModelProtocol::Chat
    );
}

#[test]
fn windows_junie_native_chat_route_does_not_enable_responses_conversion() {
    let required = [Text, Streaming, Tools];
    let chat = model_types::ApiInfo {
        id: "junie-chat-fixture".into(),
        adapter: "openai-compatible".into(),
        url: "http://127.0.0.1:3210/v1".into(),
        protocols: None,
    };
    let source = super::super::source_protocol("junie", &chat).unwrap();
    let route =
        select_api(&chat, "openai-compatible", source, &required, &required, &[], Execution::Relay)
            .unwrap();
    assert_eq!(route.endpoint.protocol, ModelProtocol::Chat);
    assert_eq!(route.endpoint.url, "http://127.0.0.1:3210/v1/chat/completions");
    assert_eq!(route.endpoint.authentication, ProtocolAuthentication::Bearer {});

    let responses = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai-responses".into(),
        url: "http://127.0.0.1:3210/backend-api/codex/responses".into(),
        protocols: None,
    };
    let source = super::super::source_protocol("junie", &responses).unwrap();
    let rejection =
        select_api(&responses, "openai", source, &required, &required, &[], Execution::Relay)
            .unwrap_err();
    assert_eq!(rejection.reasons, [RouteRejection::ConversionUnavailable]);
}

#[test]
fn windows_junie_rejects_the_stock_launcher_before_writing_model_credentials() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "junie.exe".into(),
        args: vec!["--acp=true".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:junie".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    let error = AcpLaunchProfile::new_for_agent("junie", &config, identity.clone())
        .err()
        .expect("Junie private launch directory remains gated");
    assert_eq!(
        error.to_string(),
        "private ACP launch directory ACL verification unavailable for this adapter"
    );
    // GLM's existing DACL constructor is only a test fixture to reach Junie's
    // independent driver guard; it does not authorize a Junie launch.
    let mut profile = AcpLaunchProfile::new_for_agent("glm-acp-agent", &config, identity).unwrap();
    let original_env = profile.config().env.clone();
    let directory = profile.directory().to_path_buf();
    let original_files = std::fs::read_dir(&directory).unwrap().count();
    profile.model_supports_tool_call = true;

    let error = configure(&mut profile, "http://127.0.0.1:12345/", r"C:\workspace").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Junie session_model requires reviewed Windows isolation for the ACP and MCP processes"
    );
    assert!(!profile.directory().join("junie.json").exists());
    assert!(!profile.config().env.contains_key("SHIJU_JUNIE_CONFIG"));
    assert!(profile.session_model_id.is_none());
    assert_eq!(profile.config().env, original_env);
    assert_eq!(profile.config().command, config.command);
    assert_eq!(profile.config().args, config.args);
    assert_eq!(std::fs::read_dir(&directory).unwrap().count(), original_files);
    drop(profile);
    assert!(!directory.exists());
}

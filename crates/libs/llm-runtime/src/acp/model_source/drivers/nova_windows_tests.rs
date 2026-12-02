use super::*;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_nova_keeps_both_model_sources_gated() {
    assert_eq!(
        super::super::capabilities("nova"),
        [
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Unsupported {
                source: Source::CliLocal,
                reason: Reason::UnsupportedCli,
            },
        ]
    );
}

#[test]
fn windows_nova_keeps_messages_protocol_with_responses_model() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai-responses".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    };
    assert_eq!(
        super::super::source_protocol("nova", &api).unwrap(),
        model_protocols::ModelProtocol::Messages
    );
}

#[test]
fn windows_nova_rejects_model_binding_before_writing_relay_config() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "nova.exe".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:nova".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    // GLM supplies the shared DACL-verified profile used to exercise this driver.
    let mut profile = AcpLaunchProfile::new_for_agent("glm-acp-agent", &config, identity).unwrap();
    let initial_env = profile.config().env.clone();

    let error = configure(&mut profile, "http://127.0.0.1:12345/").unwrap_err();

    assert_eq!(error.to_string(), WINDOWS_RUNTIME_UNAVAILABLE);
    assert_eq!(profile.config().env, initial_env);
    assert!(profile.session_model_id.is_none());
    assert!(!profile.directory().join("nova-model.json").exists());
}

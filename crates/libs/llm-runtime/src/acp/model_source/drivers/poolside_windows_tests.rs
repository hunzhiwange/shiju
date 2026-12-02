use super::*;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_poolside_keeps_both_model_sources_gated() {
    let capabilities = super::super::capabilities("poolside");
    for source in [Source::SessionModel, Source::CliLocal] {
        assert!(capabilities.contains(&Capability::Unsupported {
            source,
            reason: Reason::UnsupportedCli,
        }));
    }
}

#[test]
fn windows_poolside_keeps_chat_client_protocol_for_responses_models() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    };
    assert_eq!(
        super::super::source_protocol("poolside", &api).unwrap(),
        model_protocols::ModelProtocol::Chat
    );
}

#[test]
fn windows_poolside_rejects_unreviewed_launch_before_injecting_relay_configuration() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "pool.exe".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:poolside".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    // GLM is the only Windows profile constructor using the private DACL path today.
    let mut profile = AcpLaunchProfile::new_for_agent("glm-acp-agent", &config, identity).unwrap();
    let original_env = profile.config().env.clone();
    let error = configure(&mut profile, "http://127.0.0.1:12345/").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Poolside session_model requires a reviewed Windows Docker and host isolation launcher"
    );
    assert_eq!(profile.config().env, original_env);
    assert!(profile.session_model_id.is_none());
}

use super::*;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

#[test]
fn windows_cortex_code_pending_runtime_rejects_both_model_sources() {
    let capabilities = super::super::capabilities("cortex-code");
    for source in [AcpModelSource::SessionModel, AcpModelSource::CliLocal] {
        assert!(capabilities.contains(&AcpModelSourceCapability::Unsupported {
            source,
            reason: AcpModelSourceRejectionReason::UnsupportedCli,
        }));
    }
}

#[test]
fn windows_cortex_code_uses_chat_client_protocol_for_both_upstreams() {
    for (model, endpoint) in [
        ("fixture-cortex-chat", "chat/completions"),
        ("gpt-6.1-sol", "responses"),
    ] {
        let api = model_types::ApiInfo {
            id: model.into(),
            adapter: "openai".into(),
            url: format!("https://example.invalid/v1/{endpoint}"),
            protocols: None,
        };
        assert_eq!(
            super::super::source_protocol("cortex-code", &api).unwrap(),
            model_protocols::ModelProtocol::Chat
        );
    }
}

#[test]
fn windows_cortex_code_rejects_managed_launch_before_writing_relay_config() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "cortex.exe".into(),
        args: vec!["acp".into(), "serve".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:cortex-code".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    // Reuse the Windows private profile constructor to exercise the driver directly.
    let mut profile = AcpLaunchProfile::new_for_agent("glm-acp-agent", &config, identity).unwrap();
    let initial_env = profile.config().env.clone();
    let error = configure(&mut profile, "http://127.0.0.1:12345/", ".").unwrap_err();
    assert_eq!(error.to_string(), WINDOWS_ISOLATION_UNAVAILABLE);
    assert_eq!(profile.config().env, initial_env);
    assert!(profile.session_model_id.is_none());
    assert!(!profile.directory().join("cortex-launch.json").exists());
}

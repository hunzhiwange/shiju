use super::{AcpLaunchProfile, configure};
use agent_config::schema::AcpAgentConfig;
use model_protocols::ModelProtocol;
use model_transport::RelayIdentity;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

#[test]
fn windows_amp_acp_uses_messages_independent_of_upstream_protocol() {
    for (adapter, url) in [
        ("anthropic", "https://example.invalid/v1/messages"),
        ("openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api = model_types::ApiInfo {
            id: "fixture".into(),
            adapter: adapter.into(),
            url: url.into(),
            protocols: None,
        };
        assert_eq!(
            super::super::source_protocol("amp-acp", &api).unwrap(),
            ModelProtocol::Messages,
        );
    }
}

#[test]
fn windows_amp_acp_keeps_unreviewed_model_sources_and_skill_mount_closed() {
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(super::super::capabilities("amp-acp").contains(
            &AcpModelSourceCapability::Unsupported {
                source,
                reason: AcpModelSourceRejectionReason::UnsupportedCli,
            },
        ));
    }
    assert!(crate::acp::skill_mounts::validate("amp-acp", false).is_ok());
    assert!(crate::acp::skill_mounts::validate("amp-acp", true).is_err());
}

#[test]
fn windows_amp_acp_refuses_relay_before_publishing_environment_or_state() {
    let config = AcpAgentConfig {
        command: "node.exe".into(),
        ..Default::default()
    };
    let identity = RelayIdentity {
        tenant: Default::default(),
        project: "amp-windows-test".into(),
        session: "session".into(),
        provider: "fixture".into(),
        model: "model".into(),
        generation: 0,
    };
    // Use GLM's DACL-verified profile to exercise the Amp driver's own gate.
    let mut profile = AcpLaunchProfile::new_for_agent("glm-acp-agent", &config, identity).unwrap();
    profile.model_supports_tool_call = true;
    let original_env = profile.config().env.clone();
    let error = configure(&mut profile, "http://127.0.0.1:12345/").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Amp session_model requires a reviewed Windows Worker and private state boundary"
    );
    assert_eq!(profile.config().env, original_env);
    assert!(profile.session_model_id.is_none());
    assert!(!profile.directory().join("acp-amp-state").exists());
}

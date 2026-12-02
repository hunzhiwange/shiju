use super::*;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_poolside_keeps_managed_model_and_mounts_gated() {
    assert!(matches!(
        super::super::capabilities("poolside").as_slice(),
        [
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    ));
    assert!(
        crate::acp::model_source::verify_session_model_launch(
            "poolside",
            "/usr/bin/pool",
            &["acp".into()]
        )
        .unwrap_err()
        .to_string()
        .contains("no verified Linux session_model launch")
    );
    assert!(crate::acp::skill_mounts::validate("poolside", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(crate::acp::request::validate_linux_session_mcp("poolside", source, true).is_err());
        assert!(crate::acp::request::validate_linux_session_mcp("poolside", source, false).is_ok());
    }
}

#[test]
fn acp_linux_poolside_does_not_overlay_relay_on_unreviewed_launch() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "/usr/bin/pool".into(),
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
    let mut profile = AcpLaunchProfile::new(&config, identity).unwrap();
    let original_env = profile.config().env.clone();
    let error = configure(&mut profile, "http://127.0.0.1:12345/").unwrap_err();
    assert!(error.to_string().contains("requires Linux isolation"));
    assert_eq!(profile.config().env, original_env);
    assert!(profile.session_model_id.is_none());
}

#[test]
fn acp_linux_poolside_responses_model_keeps_chat_client_protocol() {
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

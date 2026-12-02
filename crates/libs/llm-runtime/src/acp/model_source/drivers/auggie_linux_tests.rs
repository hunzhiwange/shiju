use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_auggie_managed_model_remains_gated() {
    let capabilities = super::super::capabilities("auggie");
    assert!(capabilities.contains(&Capability::Supported { source: Source::CliLocal }));
    assert!(capabilities.contains(&Capability::Unsupported {
        source: Source::SessionModel,
        reason: Reason::UnsupportedCli,
    }));
    assert_eq!(acp_agent_registry::reviewed_agent_command("auggie").unwrap(), None);
    let error = model_source::verify_session_model_launch("auggie", "auggie", &["--acp".into()])
        .unwrap_err();
    assert_eq!(error.to_string(), "auggie: no verified Linux session_model launch");
}

#[test]
fn acp_linux_auggie_client_protocol_stays_chat_for_responses_upstream() {
    let api = serde_json::from_value(serde_json::json!({
        "id": "fixture",
        "adapter": "openai",
        "url": "https://example.invalid/v1/responses"
    }))
    .unwrap();
    assert_eq!(
        super::super::source_protocol("auggie", &api).unwrap(),
        model_protocols::ModelProtocol::Chat
    );
}

#[test]
fn acp_linux_auggie_selected_resources_require_verified_launch() {
    assert!(skill_mounts::validate("auggie", false).is_ok());
    assert!(skill_mounts::validate("auggie", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("auggie", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("auggie", source, true).is_err());
    }
}

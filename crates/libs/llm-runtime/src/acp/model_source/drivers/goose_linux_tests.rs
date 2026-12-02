use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_goose_install_does_not_advertise_managed_models() {
    let capabilities = super::super::capabilities("goose");
    assert!(capabilities.contains(&Capability::Supported { source: Source::CliLocal }));
    assert!(capabilities.contains(&Capability::Unsupported {
        source: Source::SessionModel,
        reason: Reason::UnsupportedCli,
    }));
    let error = model_source::validate_linux_session_model_target("goose").unwrap_err();
    assert_eq!(error.to_string(), "goose: no verified Linux session_model launch");
}

#[test]
fn acp_linux_goose_uses_chat_regardless_of_upstream_protocol() {
    for endpoint in ["chat/completions", "responses"] {
        let api = serde_json::from_value(serde_json::json!({
            "id": "fixture",
            "adapter": "openai",
            "url": format!("https://example.invalid/v1/{endpoint}")
        }))
        .unwrap();
        assert_eq!(
            super::super::source_protocol("goose", &api).unwrap(),
            model_protocols::ModelProtocol::Chat
        );
    }
}

#[test]
fn acp_linux_goose_rejects_selected_session_mounts() {
    assert!(skill_mounts::validate("goose", false).is_ok());
    assert!(skill_mounts::validate("goose", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("goose", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("goose", source, true).is_err());
    }
}

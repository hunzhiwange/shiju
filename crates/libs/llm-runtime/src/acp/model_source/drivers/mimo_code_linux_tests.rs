use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_mimo_code_separates_native_and_managed_model_sources() {
    assert_eq!(
        super::super::capabilities("mimo-code"),
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
    assert!(model_source::validate_linux_session_model_target("mimo-code").is_err());
}

#[test]
fn acp_linux_mimo_code_responses_model_keeps_chat_client_protocol() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    };
    assert_eq!(
        super::super::source_protocol("mimo-code", &api).unwrap(),
        model_protocols::ModelProtocol::Chat
    );
}

#[test]
fn acp_linux_mimo_code_requires_native_grant_and_rejects_selected_mounts() {
    assert!(acp_client::AcpClient::ensure_desktop_native_access("mimo-code", false).is_err());
    assert!(acp_client::AcpClient::ensure_desktop_native_access("mimo-code", true).is_ok());
    assert!(skill_mounts::validate("mimo-code", false).is_ok());
    assert!(skill_mounts::validate("mimo-code", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("mimo-code", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("mimo-code", source, true).is_err());
    }
}

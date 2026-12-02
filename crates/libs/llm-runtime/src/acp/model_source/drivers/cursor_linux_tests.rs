use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

#[test]
fn acp_linux_cursor_does_not_advertise_the_review_candidate() {
    assert_eq!(
        super::super::capabilities("cursor"),
        [
            AcpModelSourceCapability::Unsupported {
                source: AcpModelSource::SessionModel,
                reason: AcpModelSourceRejectionReason::UnsupportedCli,
            },
            AcpModelSourceCapability::Supported {
                source: AcpModelSource::CliLocal,
            },
        ],
    );
    assert!(model_source::validate_linux_session_model_target("cursor").is_err());
    assert!(!skill_mounts::linux_reviewed_skill_target("cursor"));
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(request::validate_linux_session_mcp("cursor", source, true).is_err());
        assert!(request::validate_linux_session_mcp("cursor", source, false).is_ok());
    }
}

#[test]
fn acp_linux_cursor_model_bridge_uses_chat_for_responses_upstream() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        url: "https://example.invalid/v1/responses".into(),
        adapter: "openai-responses".into(),
        protocols: None,
    };
    assert_eq!(
        super::super::source_protocol("cursor", &api).unwrap(),
        model_protocols::ModelProtocol::Chat,
    );
}

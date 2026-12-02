use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

#[test]
fn acp_linux_codebuddy_model_source_remains_gated() {
    assert_eq!(
        super::super::capabilities("codebuddy"),
        vec![
            AcpModelSourceCapability::Unsupported {
                source: AcpModelSource::SessionModel,
                reason: AcpModelSourceRejectionReason::UnsupportedCli,
            },
            AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal },
        ]
    );
    assert!(model_source::validate_linux_session_model_target("codebuddy").is_err());
}

#[test]
fn acp_linux_codebuddy_keeps_chat_wire_for_both_connection_protocols() {
    for (adapter, path) in [
        ("openai-compatible", "chat/completions"),
        ("openai-responses", "responses"),
    ] {
        let api = model_types::ApiInfo {
            id: "fixture-codebuddy".into(),
            adapter: adapter.into(),
            url: format!("https://example.invalid/v1/{path}"),
            protocols: None,
        };
        assert_eq!(
            super::super::source_protocol("codebuddy", &api).unwrap(),
            model_protocols::ModelProtocol::Chat
        );
    }
}

#[test]
fn acp_linux_codebuddy_selected_mounts_remain_gated_for_both_sources() {
    assert!(skill_mounts::validate("codebuddy", false).is_ok());
    assert!(skill_mounts::validate("codebuddy", true).is_err());
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(request::validate_linux_session_mcp("codebuddy", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("codebuddy", source, true).is_err());
    }
}

use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

#[test]
fn acp_linux_cortex_code_keeps_native_account_separate_from_bound_provider() {
    let capabilities = super::super::capabilities("cortex-code");
    assert!(capabilities.contains(&AcpModelSourceCapability::Supported {
        source: AcpModelSource::CliLocal,
    }));
    assert!(capabilities.contains(&AcpModelSourceCapability::Unsupported {
        source: AcpModelSource::SessionModel,
        reason: AcpModelSourceRejectionReason::UnsupportedCli,
    }));
}

#[test]
fn acp_linux_cortex_code_responses_model_keeps_chat_client_protocol() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    };
    assert_eq!(
        super::super::source_protocol("cortex-code", &api).unwrap(),
        model_protocols::ModelProtocol::Chat
    );
}

#[test]
fn acp_linux_cortex_code_provider_and_mounts_require_reviewed_isolation() {
    assert!(model_source::validate_linux_session_model_target("cortex-code").is_err());
    let error = model_source::verify_session_model_launch(
        "cortex-code",
        "/private/cortex",
        &["acp".into(), "serve".into()],
    )
    .unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
    assert!(skill_mounts::validate("cortex-code", true).is_err());
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(request::validate_linux_session_mcp("cortex-code", source, true).is_err());
        assert!(request::validate_linux_session_mcp("cortex-code", source, false).is_ok());
    }
}

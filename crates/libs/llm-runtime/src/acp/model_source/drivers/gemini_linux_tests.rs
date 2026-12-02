use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_gemini_production_capabilities_keep_candidate_gated() {
    let capabilities = super::super::capabilities("gemini");
    assert!(capabilities.contains(&Capability::Supported { source: Source::CliLocal }));
    assert!(capabilities.contains(&Capability::Unsupported {
        source: Source::SessionModel,
        reason: Reason::UnsupportedCli,
    }));
    let error = model_source::validate_linux_session_model_target("gemini").unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
    assert!(skill_mounts::validate("gemini", false).is_ok());
    assert!(skill_mounts::validate("gemini", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("gemini", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("gemini", source, true).is_err());
    }
}

use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

#[test]
fn acp_linux_codebuddy_model_source_remains_gated() {
    let capabilities = super::super::capabilities("codebuddy");
    assert!(capabilities.iter().any(|capability| matches!(
        capability,
        AcpModelSourceCapability::Unsupported {
            source: AcpModelSource::SessionModel,
            reason: AcpModelSourceRejectionReason::UnsupportedCli,
        }
    )));
    assert!(model_source::validate_linux_session_model_target("codebuddy").is_err());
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

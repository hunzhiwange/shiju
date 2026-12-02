use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

#[test]
fn acp_linux_autohand_advertises_cli_local_only() {
    let capabilities = super::super::capabilities("autohand");
    assert!(capabilities.contains(&AcpModelSourceCapability::Supported {
        source: AcpModelSource::CliLocal,
    }));
    assert!(capabilities.contains(&AcpModelSourceCapability::Unsupported {
        source: AcpModelSource::SessionModel,
        reason: AcpModelSourceRejectionReason::UnsupportedCli,
    }));
}

#[test]
fn acp_linux_autohand_unreviewed_session_model_and_mounts_fail_closed() {
    assert!(model_source::validate_linux_session_model_target("autohand").is_err());
    assert!(!skill_mounts::linux_reviewed_skill_target("autohand"));
    assert!(skill_mounts::validate("autohand", true).is_err());
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(request::validate_linux_session_mcp("autohand", source, true).is_err());
        assert!(request::validate_linux_session_mcp("autohand", source, false).is_ok());
    }
}

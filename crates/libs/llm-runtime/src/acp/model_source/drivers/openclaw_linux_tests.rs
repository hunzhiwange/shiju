use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource::{CliLocal, SessionModel},
    AcpModelSourceCapability::{Supported, Unsupported},
    AcpModelSourceRejectionReason::UnsupportedCli,
};

#[test]
fn acp_linux_openclaw_keeps_managed_capabilities_gated() {
    let sources = super::super::capabilities("openclaw");
    assert!(sources.contains(&Supported { source: CliLocal }));
    assert!(sources.contains(&Unsupported { source: SessionModel, reason: UnsupportedCli }));
    assert!(model_source::validate_linux_session_model_target("openclaw").is_err());

    assert!(skill_mounts::validate("openclaw", false).is_ok());
    assert!(skill_mounts::validate("openclaw", true).is_err());
    for source in [CliLocal, SessionModel] {
        assert!(request::validate_linux_session_mcp("openclaw", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("openclaw", source, true).is_err());
    }
}

#[test]
fn acp_linux_openclaw_native_tools_require_current_full_access() {
    let denied =
        acp_client::AcpClient::ensure_desktop_native_access("openclaw", false).unwrap_err();
    assert!(denied.to_string().contains("requires a current full access grant"));
    assert!(acp_client::AcpClient::ensure_desktop_native_access("openclaw", true).is_ok());
}

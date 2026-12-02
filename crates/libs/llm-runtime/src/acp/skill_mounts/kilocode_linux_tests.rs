use crate::acp::{model_source, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_kilocode_keeps_private_model_and_selected_skill_gated() {
    assert_eq!(
        model_source::drivers::capabilities("kilocode"),
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
    assert!(model_source::validate_linux_session_model_target("kilocode").is_err());
    assert!(skill_mounts::validate("kilocode", true).is_err());
    assert!(skill_mounts::validate("kilocode", false).is_ok());
}

#[test]
fn acp_linux_kilocode_keeps_native_access_and_mcp_gated() {
    assert!(acp_client::AcpClient::ensure_desktop_native_access("kilocode", false).is_err());
    assert!(acp_client::AcpClient::ensure_desktop_native_access("kilocode", true).is_ok());
    assert!(
        crate::acp::request::validate_linux_session_mcp("kilocode", Source::CliLocal, true)
            .is_err()
    );
    assert!(
        crate::acp::request::validate_linux_session_mcp("kilocode", Source::SessionModel, true)
            .is_err()
    );
}

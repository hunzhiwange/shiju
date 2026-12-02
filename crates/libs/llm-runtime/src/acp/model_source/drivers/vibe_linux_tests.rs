use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_vibe_does_not_advertise_candidate_model_binding() {
    let capabilities = super::super::capabilities("vibe");
    assert!(capabilities.contains(&Capability::Supported { source: Source::CliLocal }));
    assert!(capabilities.contains(&Capability::Unsupported {
        source: Source::SessionModel,
        reason: Reason::UnsupportedCli,
    }));
    let error = model_source::validate_linux_session_model_target("vibe").unwrap_err();
    assert_eq!(error.to_string(), "vibe: no verified Linux session_model launch");
}

#[test]
fn acp_linux_vibe_requires_verified_session_mounts() {
    assert!(skill_mounts::validate("vibe", false).is_ok());
    assert!(skill_mounts::validate("vibe", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("vibe", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("vibe", source, true).is_err());
    }
}

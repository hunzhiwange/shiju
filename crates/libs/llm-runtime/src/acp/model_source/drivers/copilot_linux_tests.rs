use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_copilot_fixed_install_does_not_enable_host_model_selection() {
    assert!(acp_agent_registry::linux_native_only("copilot"));
    let capabilities = super::super::capabilities("copilot");
    assert!(capabilities.contains(&Capability::Supported { source: Source::CliLocal }));
    assert!(capabilities.contains(&Capability::Unsupported {
        source: Source::SessionModel,
        reason: Reason::UnsupportedCli,
    }));
    let error = model_source::validate_linux_session_model_target("copilot").unwrap_err();
    assert_eq!(error.to_string(), "copilot: no verified Linux session_model launch");
}

#[test]
fn acp_linux_copilot_selected_mounts_require_target_review() {
    for backend in ["copilot", "github-copilot"] {
        assert!(skill_mounts::validate(backend, false).is_ok());
        assert!(skill_mounts::validate(backend, true).is_err());
        for source in [Source::CliLocal, Source::SessionModel] {
            assert!(request::validate_linux_session_mcp(backend, source, false).is_ok());
            assert!(request::validate_linux_session_mcp(backend, source, true).is_err());
        }
    }
}

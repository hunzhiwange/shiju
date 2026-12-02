use super::super::capabilities;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_aionrs_keeps_managed_routes_gated() {
    assert!(!acp_agent_registry::builtin_agent_install_supported("aionrs"));
    assert!(crate::acp::model_source::validate_linux_session_model_target("aionrs").is_err());
    assert!(crate::acp::skill_mounts::validate("aionrs", true).is_err());
    assert_eq!(
        capabilities("aionrs"),
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported {
                source: Source::CliLocal,
            },
        ]
    );
}

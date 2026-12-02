use super::super::{capabilities, linux_driver};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_aionrs_keeps_managed_routes_gated() {
    assert!(!acp_agent_registry::builtin_agent_install_supported("aionrs"));
    assert!(matches!(acp_agent_registry::reviewed_agent_command("aionrs"), Ok(None)));
    assert!(linux_driver("aionrs").is_none());
    assert!(crate::acp::model_source::validate_linux_session_model_target("aionrs").is_err());
    assert!(crate::acp::skill_mounts::validate("aionrs", true).is_err());
    let mounts = crate::acp::skill_mounts::linux_mounts("aionrs");
    assert!(mounts.skills.is_none());
    assert!(mounts.mcp.is_none());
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

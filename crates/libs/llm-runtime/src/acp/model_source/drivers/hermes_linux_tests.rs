use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_hermes_local_install_does_not_enable_host_model_or_mounts() {
    assert!(matches!(
        acp_agent_registry::verify_reviewed_agent_executable("hermes", "/missing-hermes"),
        Err(_)
    ));
    assert_eq!(
        acp_agent_registry::builtin_agent_install_supported("hermes"),
        crate::acp::model_source::LINUX_GNU
    );
    assert!(super::super::linux_driver("hermes").is_none());
    assert!(crate::acp::model_source::validate_linux_session_model_target("hermes").is_err());
    assert!(crate::acp::skill_mounts::validate("hermes", true).is_err());
    let mounts = crate::acp::skill_mounts::linux_mounts("hermes");
    assert!(mounts.skills.is_none());
    assert!(mounts.mcp.is_none());
    assert!(acp_client::AcpClient::ensure_desktop_native_access("hermes", false).is_err());
    assert_eq!(
        super::super::capabilities("hermes"),
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
}

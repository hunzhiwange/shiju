use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_snow_native_install_does_not_enable_managed_capabilities() {
    assert!(acp_agent_registry::linux_native_only("snow"));
    assert_eq!(
        super::super::capabilities("snow"),
        [
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
    let error = super::super::super::verify_session_model_launch(
        "snow",
        "/usr/bin/snow",
        &["--acp".into()],
    )
    .unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
}

#[test]
fn acp_linux_snow_keeps_mounts_gated_for_both_model_sources() {
    use crate::acp::{request, skill_mounts};

    assert!(skill_mounts::validate("snow", false).is_ok());
    assert!(skill_mounts::validate("snow", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("snow", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("snow", source, true).is_err());
    }
}

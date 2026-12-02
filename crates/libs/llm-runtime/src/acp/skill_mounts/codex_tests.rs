#[test]
#[cfg(not(target_os = "linux"))]
fn acp_skill_mount_codex_accepts_native_contract() {
    assert!(super::super::validate("codex", true).is_ok());
    assert!(super::super::validate("codex", false).is_ok());
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_codex_keeps_unverified_host_mounts_and_model_source_gated() {
    use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};

    assert!(super::super::validate("codex", false).is_ok());
    assert!(super::super::validate("codex", true).is_err());
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(crate::acp::request::validate_linux_session_mcp("codex", source, false).is_ok());
        assert!(crate::acp::request::validate_linux_session_mcp("codex", source, true).is_err());
    }
    assert!(crate::acp::model_source::validate_linux_session_model_target("codex").is_err());
    let capabilities = crate::acp::model_source::drivers::capabilities("codex");
    assert!(capabilities.iter().any(|entry| matches!(
        entry,
        AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal }
    )));
    assert!(capabilities.iter().any(|entry| matches!(
        entry,
        AcpModelSourceCapability::Unsupported { source: AcpModelSource::SessionModel, .. }
    )));
}

use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};

#[test]
fn acp_linux_kiro_advertises_native_source_and_gates_managed_capabilities() {
    assert!(acp_agent_registry::linux_native_only("kiro"));
    let sources = super::super::capabilities("kiro");
    assert!(
        sources.contains(&AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal })
    );
    assert!(model_source::validate_linux_session_model_target("kiro").is_err());
    assert!(skill_mounts::validate("kiro", false).is_ok());
    assert!(skill_mounts::validate("kiro", true).is_err());
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(request::validate_linux_session_mcp("kiro", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("kiro", source, true).is_err());
    }
}

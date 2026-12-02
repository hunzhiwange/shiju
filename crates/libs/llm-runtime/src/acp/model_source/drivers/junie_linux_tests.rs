use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};

#[test]
fn acp_linux_junie_keeps_the_stock_entry_native_only() {
    assert!(acp_agent_registry::linux_native_only("junie"));
    let sources = super::super::capabilities("junie");
    assert_eq!(
        sources.contains(&AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal }),
        model_source::LINUX_GNU
    );
    assert!(model_source::validate_linux_session_model_target("junie").is_err());
    assert!(skill_mounts::validate("junie", false).is_ok());
    assert!(skill_mounts::validate("junie", true).is_err());
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(request::validate_linux_session_mcp("junie", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("junie", source, true).is_err());
    }
}

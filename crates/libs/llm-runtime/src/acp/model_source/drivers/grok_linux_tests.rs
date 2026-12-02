use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::AcpModelSource;

#[test]
fn acp_linux_grok_keeps_projected_capabilities_gated() {
    assert!(acp_agent_registry::linux_native_only("grok"));
    assert!(model_source::validate_linux_session_model_target("grok").is_err());
    assert!(!skill_mounts::linux_reviewed_skill_target("grok"));
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(request::validate_linux_session_mcp("grok", source, true).is_err());
        assert!(request::validate_linux_session_mcp("grok", source, false).is_ok());
    }
}

use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_qwen_fixed_install_does_not_enable_managed_capabilities() {
    assert!(acp_agent_registry::linux_native_only("qwen"));
    let sources = super::super::capabilities("qwen");
    assert!(sources.contains(&Capability::Supported { source: Source::CliLocal }));
    assert!(sources.contains(&Capability::Unsupported {
        source: Source::SessionModel,
        reason: Reason::UnsupportedCli,
    }));
    assert!(model_source::validate_linux_session_model_target("qwen").is_err());
    assert!(skill_mounts::validate("qwen", false).is_ok());
    assert!(skill_mounts::validate("qwen", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("qwen", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("qwen", source, true).is_err());
    }
}

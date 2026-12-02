use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability, AcpModelSourceRejectionReason,
};

#[test]
fn acp_linux_kimi_keeps_unreviewed_host_capabilities_gated() {
    assert!(acp_agent_registry::linux_native_only("kimi"));
    assert!(model_source::validate_linux_session_model_target("kimi").is_err());
    assert_eq!(
        super::super::capabilities("kimi"),
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: AcpModelSourceRejectionReason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
    assert!(!skill_mounts::linux_reviewed_skill_target("kimi"));
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("kimi", source, true).is_err());
        assert!(request::validate_linux_session_mcp("kimi", source, false).is_ok());
    }
}

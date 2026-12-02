use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_deepagents_production_gates_stay_closed_for_the_v6_candidate() {
    if cfg!(target_os = "linux") {
        assert!(!super::supports_session_view_target());
        let error = model_source::validate_linux_session_model_target("deepagents").unwrap_err();
        assert_eq!(error.to_string(), "deepagents: no verified Linux session_model launch");
        let capabilities = super::super::capabilities("deepagents");
        assert!(capabilities.contains(&Capability::Supported { source: Source::CliLocal }));
        assert!(capabilities.contains(&Capability::Unsupported {
            source: Source::SessionModel,
            reason: Reason::UnsupportedCli,
        }));
        assert!(skill_mounts::validate("deepagents", false).is_ok());
        assert!(skill_mounts::validate("deepagents", true).is_err());
        for source in [Source::CliLocal, Source::SessionModel] {
            assert!(request::validate_linux_session_mcp("deepagents", source, false).is_ok());
            assert!(request::validate_linux_session_mcp("deepagents", source, true).is_err());
        }
    }
}

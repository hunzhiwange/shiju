use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::AcpModelSource;

#[test]
fn acp_linux_cursor_does_not_advertise_the_review_candidate() {
    assert!(model_source::validate_linux_session_model_target("cursor").is_err());
    assert!(!skill_mounts::linux_reviewed_skill_target("cursor"));
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(request::validate_linux_session_mcp("cursor", source, true).is_err());
        assert!(request::validate_linux_session_mcp("cursor", source, false).is_ok());
    }
}

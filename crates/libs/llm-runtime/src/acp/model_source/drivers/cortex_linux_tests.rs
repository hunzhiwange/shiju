use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::AcpModelSource;

#[test]
fn acp_linux_cortex_code_provider_and_mounts_require_reviewed_isolation() {
    assert!(model_source::validate_linux_session_model_target("cortex-code").is_err());
    let error = model_source::verify_session_model_launch(
        "cortex-code",
        "/private/cortex",
        &["acp".into(), "serve".into()],
    )
    .unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
    assert!(skill_mounts::validate("cortex-code", true).is_err());
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(request::validate_linux_session_mcp("cortex-code", source, true).is_err());
        assert!(request::validate_linux_session_mcp("cortex-code", source, false).is_ok());
    }
}

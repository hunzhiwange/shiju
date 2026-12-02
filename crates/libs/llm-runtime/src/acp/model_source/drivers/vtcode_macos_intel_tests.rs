use crate::acp::source_selection::validate_source_capability;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_macos_intel_vtcode_rejects_session_model_before_launch() {
    let capabilities = super::super::capabilities("vtcode");

    assert_eq!(
        validate_source_capability(&capabilities, Source::SessionModel),
        Err(Reason::UnsupportedCli)
    );
    assert_eq!(validate_source_capability(&capabilities, Source::CliLocal), Ok(()));
}

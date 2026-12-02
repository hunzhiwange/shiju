use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

const AGENT: &str = "corust-agent";

#[test]
fn acp_linux_corust_agent_keeps_native_and_private_model_contracts_separate() {
    let capabilities = super::super::capabilities(AGENT);
    assert!(capabilities.contains(&AcpModelSourceCapability::Supported {
        source: AcpModelSource::CliLocal,
    }));
    assert!(capabilities.contains(&AcpModelSourceCapability::Unsupported {
        source: AcpModelSource::SessionModel,
        reason: AcpModelSourceRejectionReason::UnsupportedCli,
    }));
    let error = crate::acp::model_source::validate_linux_session_model_target(AGENT).unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
}

#[test]
fn acp_linux_corust_agent_rejects_explicit_skill_and_mcp_mounts() {
    assert!(crate::acp::skill_mounts::validate(AGENT, false).is_ok());
    assert!(crate::acp::skill_mounts::validate(AGENT, true).is_err());
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(crate::acp::request::validate_linux_session_mcp(AGENT, source, false).is_ok());
        assert!(crate::acp::request::validate_linux_session_mcp(AGENT, source, true).is_err());
    }
}

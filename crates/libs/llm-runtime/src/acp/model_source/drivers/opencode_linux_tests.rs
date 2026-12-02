use crate::acp::{model_source, request, skill_mounts};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

#[test]
fn acp_linux_opencode_keeps_managed_model_and_tool_projection_gated() {
    assert!(acp_agent_registry::linux_native_only("opencode"));
    let sources = super::super::capabilities("opencode");
    assert!(
        sources.contains(&AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal })
    );
    assert!(
        sources.contains(&AcpModelSourceCapability::Unsupported {
            source: AcpModelSource::SessionModel,
            reason: AcpModelSourceRejectionReason::UnsupportedCli,
        })
    );
    assert!(model_source::validate_linux_session_model_target("opencode").is_err());
    assert!(skill_mounts::validate("opencode", false).is_ok());
    assert!(skill_mounts::validate("opencode", true).is_err());
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(request::validate_linux_session_mcp("opencode", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("opencode", source, true).is_err());
    }
}

#[test]
fn acp_linux_opencode_resolves_wire_protocol_from_selected_model() {
    for (id, path, expected) in [
        ("gpt-6.1-sol", "responses", ModelProtocol::Responses),
        ("gpt-5.5", "chat/completions", ModelProtocol::Chat),
    ] {
        let api = ApiInfo {
            id: id.into(),
            url: format!("https://example.invalid/v1/{path}"),
            adapter: "openai".into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("opencode", &api).unwrap(), expected);
    }
}

#[test]
fn acp_linux_opencode_requires_current_full_access_for_native_tools() {
    assert!(acp_client::AcpClient::ensure_desktop_native_access("opencode", false).is_err());
    assert!(acp_client::AcpClient::ensure_desktop_native_access("opencode", true).is_ok());
}

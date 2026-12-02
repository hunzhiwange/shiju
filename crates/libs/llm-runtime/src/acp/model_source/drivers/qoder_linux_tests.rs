use crate::acp::{model_source, request, skill_mounts};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_qoder_keeps_source_and_mount_gates_separate_from_installation() {
    let sources = super::super::capabilities("qoder");
    assert!(sources.contains(&Capability::Supported { source: Source::CliLocal }));
    assert!(sources.contains(&Capability::Unsupported {
        source: Source::SessionModel,
        reason: Reason::UnsupportedCli,
    }));
    assert!(model_source::validate_linux_session_model_target("qoder").is_err());
    assert!(skill_mounts::validate("qoder", false).is_ok());
    assert!(skill_mounts::validate("qoder", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("qoder", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("qoder", source, true).is_err());
    }
}

#[test]
fn acp_linux_qoder_native_tools_require_a_current_grant() {
    let error = acp_client::AcpClient::ensure_desktop_native_access("qoder", false).unwrap_err();
    assert!(error.to_string().contains("requires a current full access grant"));
    assert!(acp_client::AcpClient::ensure_desktop_native_access("qoder", true).is_ok());
}

#[test]
fn acp_linux_qoder_uses_chat_wire_independently_of_the_upstream_protocol() {
    for adapter in ["openai", "openai-responses"] {
        let api = ApiInfo {
            id: "qoder-fixture".into(),
            adapter: adapter.into(),
            url: "https://upstream.example.invalid".into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("qoder", &api).unwrap(), ModelProtocol::Chat);
    }
}

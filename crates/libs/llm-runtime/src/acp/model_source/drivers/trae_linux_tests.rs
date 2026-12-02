use crate::acp::{request, skill_mounts};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_trae_exposes_only_the_native_model_source() {
    assert!(acp_agent_registry::linux_native_only("trae"));
    assert_eq!(
        super::super::capabilities("trae"),
        [
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ],
    );
    let error = super::super::super::verify_session_model_launch(
        "trae",
        "/usr/bin/traecli",
        &["acp".into(), "serve".into()],
    )
    .unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
}

#[test]
fn acp_linux_trae_requires_a_current_grant_and_rejects_session_mounts() {
    let error = acp_client::AcpClient::ensure_desktop_native_access("trae", false).unwrap_err();
    assert!(error.to_string().contains("requires a current full access grant"));
    assert!(acp_client::AcpClient::ensure_desktop_native_access("trae", true).is_ok());

    assert!(skill_mounts::validate("trae", false).is_ok());
    assert!(skill_mounts::validate("trae", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("trae", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("trae", source, true).is_err());
    }
}

#[test]
fn acp_linux_trae_uses_chat_wire_independently_of_the_upstream_protocol() {
    for adapter in ["openai", "openai-responses"] {
        let api = ApiInfo {
            id: "trae-fixture".into(),
            adapter: adapter.into(),
            url: "https://upstream.example.invalid".into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("trae", &api).unwrap(), ModelProtocol::Chat);
    }
}

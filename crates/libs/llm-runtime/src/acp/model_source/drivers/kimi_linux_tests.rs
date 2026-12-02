use crate::acp::{model_source, request, skill_mounts};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability, AcpModelSourceRejectionReason,
};

#[test]
fn acp_linux_kimi_keeps_unreviewed_host_capabilities_gated() {
    assert!(acp_agent_registry::linux_native_only("kimi"));
    let error = model_source::validate_linux_session_model_target("kimi").unwrap_err();
    assert_eq!(error.to_string(), "kimi: no verified Linux session_model launch");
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

#[test]
fn acp_linux_kimi_wire_protocol_follows_the_selected_transport() {
    for (adapter, url, protocol) in [
        ("anthropic", "https://api.kimi.com/coding/v1", ModelProtocol::Messages),
        ("openai-compatible", "https://api.kimi.ai/coding/v1", ModelProtocol::Chat),
        (
            "openai-responses",
            "https://example.invalid/backend-api/codex/responses",
            ModelProtocol::Responses,
        ),
    ] {
        let api = ApiInfo {
            id: "fixture-model".into(),
            url: url.into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("kimi", &api).unwrap(), protocol);
    }
}

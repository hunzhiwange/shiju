use model_protocols::ModelProtocol;
use model_types::ApiInfo;

#[test]
fn acp_macos_codebuddy_uses_chat_for_both_upstream_adapters() {
    for adapter in ["openai-compatible", "openai-responses"] {
        let api = ApiInfo {
            id: "codebuddy-fixture".into(),
            url: "http://127.0.0.1:1/v1".into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(
            super::super::source_protocol("codebuddy", &api).unwrap(),
            ModelProtocol::Chat
        );
    }
}

#[cfg(target_arch = "x86_64")]
#[test]
fn acp_macos_codebuddy_intel_only_publishes_cli_local() {
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    assert_eq!(
        super::super::capabilities("codebuddy"),
        vec![
            Capability::Unsupported { source: Source::SessionModel, reason: Reason::UnsupportedCli },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
}

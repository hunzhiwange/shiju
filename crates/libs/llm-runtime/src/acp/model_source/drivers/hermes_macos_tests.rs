use model_protocols::ModelProtocol;
use model_types::ApiInfo;

#[test]
fn acp_macos_hermes_uses_chat_for_either_upstream_adapter() {
    for adapter in ["openai-compatible", "openai-responses"] {
        let api = ApiInfo {
            id: "fixture-hermes".into(),
            url: "http://127.0.0.1:1/v1".into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("hermes", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[cfg(target_arch = "x86_64")]
#[test]
fn acp_macos_hermes_intel_keeps_bound_model_gated() {
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    assert_eq!(
        super::super::capabilities("hermes"),
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ],
    );
}

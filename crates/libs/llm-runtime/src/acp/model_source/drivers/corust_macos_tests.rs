use model_protocols::ModelProtocol;
use model_types::ApiInfo;

const AGENT: &str = "corust-agent";

#[test]
fn acp_macos_corust_agent_uses_native_chat() {
    for adapter in ["openai-compatible", "openai-responses"] {
        let api = ApiInfo {
            id: "corust-fixture".into(),
            url: "http://127.0.0.1:1/v1".into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol(AGENT, &api).unwrap(), ModelProtocol::Chat);
    }
}

#[cfg(target_arch = "x86_64")]
#[test]
fn acp_macos_corust_agent_intel_keeps_managed_source_gated() {
    use crate::acp::source_selection::validate_source_capability;
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    assert!(acp_agent_registry::resolve_agent_spec(AGENT).is_some());
    let capabilities = super::super::capabilities(AGENT);
    assert_eq!(
        capabilities,
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
    assert_eq!(
        validate_source_capability(&capabilities, Source::SessionModel),
        Err(Reason::UnsupportedCli)
    );
}

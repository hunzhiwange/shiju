use super::super::source_protocol;
use model_protocols::ModelProtocol;
use model_types::ApiInfo;

#[test]
fn acp_macos_aionrs_declares_chat_for_either_upstream_adapter() {
    for adapter in ["openai-compatible", "openai-responses"] {
        let api = ApiInfo {
            id: "aionrs-fixture".into(),
            url: "http://127.0.0.1:1/v1".into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(source_protocol("aionrs", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[cfg(target_arch = "x86_64")]
#[test]
fn acp_macos_aionrs_intel_keeps_managed_source_gated() {
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    let capabilities = super::super::capabilities("aionrs");
    assert!(acp_agent_registry::resolve_agent_spec("aionrs").is_some());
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
        crate::acp::source_selection::validate_source_capability(
            &capabilities,
            Source::SessionModel,
        ),
        Err(Reason::UnsupportedCli)
    );
}

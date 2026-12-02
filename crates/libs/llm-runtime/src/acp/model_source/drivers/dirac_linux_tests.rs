use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

use super::super::{capabilities, linux_driver, source_protocol};

#[test]
fn acp_linux_dirac_keeps_bound_models_gated_and_cli_local_available() {
    assert!(linux_driver("dirac").is_none());
    let capabilities = capabilities("dirac");
    assert!(capabilities.contains(&Capability::Supported { source: Source::CliLocal }));
    assert!(capabilities.contains(&Capability::Unsupported {
        source: Source::SessionModel,
        reason: Reason::UnsupportedCli,
    }));
}

#[test]
fn acp_linux_dirac_client_protocol_is_chat_for_both_connection_contracts() {
    for (adapter, url) in [
        ("openai-compatible", "https://example.invalid/v1/chat/completions"),
        ("openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api = ApiInfo {
            id: "fixture-dirac-model".into(),
            adapter: adapter.into(),
            url: url.into(),
            protocols: None,
        };
        assert_eq!(source_protocol("dirac", &api).unwrap(), ModelProtocol::Chat);
    }
}

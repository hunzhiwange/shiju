use super::super::source_protocol;
use model_protocols::ModelProtocol;

#[test]
fn cursor_macos_client_protocol_stays_chat_for_responses_models() {
    let api = serde_json::from_value(serde_json::json!({
        "id": "gpt-6.1-sol",
        "adapter": "openai-responses",
        "url": "https://example.invalid/v1/responses"
    }))
    .unwrap();
    assert_eq!(source_protocol("cursor", &api).unwrap(), ModelProtocol::Chat);
}

#[cfg(target_arch = "x86_64")]
#[test]
fn cursor_macos_intel_limits_model_sources_to_cli_local() {
    use super::super::capabilities;
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    assert_eq!(
        capabilities("cursor"),
        vec![
            Capability::Unsupported { source: Source::SessionModel, reason: Reason::UnsupportedCli },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
}

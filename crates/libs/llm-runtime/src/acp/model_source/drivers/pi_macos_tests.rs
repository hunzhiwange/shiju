use super::super::source_protocol;
use model_protocols::ModelProtocol;

#[test]
fn pi_macos_selects_the_private_provider_protocol() {
    for (adapter, path, expected) in [
        ("openai-compatible", "chat/completions", ModelProtocol::Chat),
        ("openai-compatible", "responses", ModelProtocol::Responses),
        ("openai-responses", "responses", ModelProtocol::Responses),
    ] {
        let api = serde_json::from_value(serde_json::json!({
            "id": "fixture-pi-model",
            "adapter": adapter,
            "url": format!("http://127.0.0.1:12345/v1/{path}")
        }))
        .unwrap();
        assert_eq!(source_protocol("pi", &api).unwrap(), expected);
    }
}

#[cfg(target_arch = "x86_64")]
#[test]
fn pi_macos_intel_preserves_cli_local_and_gates_session_model() {
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    assert_eq!(
        super::super::capabilities("pi"),
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
}

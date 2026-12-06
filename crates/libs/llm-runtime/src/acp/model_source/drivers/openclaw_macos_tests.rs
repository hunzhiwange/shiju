use model_protocols::ModelProtocol;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource::{CliLocal, SessionModel},
    AcpModelSourceCapability::{Supported, Unsupported},
    AcpModelSourceRejectionReason::UnsupportedCli,
};

use super::super::{capabilities, source_protocol};

#[test]
fn acp_macos_openclaw_advertises_only_reviewed_model_sources() {
    let managed = if cfg!(target_arch = "aarch64") {
        Supported { source: SessionModel }
    } else {
        Unsupported { source: SessionModel, reason: UnsupportedCli }
    };
    assert_eq!(capabilities("openclaw"), vec![managed, Supported { source: CliLocal }]);
}

#[test]
fn acp_macos_openclaw_keeps_chat_as_the_client_protocol() {
    for (adapter, url) in [
        ("openai-compatible", "https://example.invalid/v1/chat/completions"),
        ("openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api = serde_json::from_value(serde_json::json!({
            "id": "fixture-model",
            "adapter": adapter,
            "url": url,
        }))
        .unwrap();
        assert_eq!(source_protocol("openclaw", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn acp_macos_openclaw_limits_native_responses_to_the_official_openai_route() {
    use super::super::openclaw::uses_native_responses;

    let official = model_types::ApiInfo {
        id: "gpt-6.2-sol".into(),
        url: "https://api.openai.com/v1".into(),
        adapter: "openai-responses".into(),
        protocols: None,
    };
    assert_eq!(
        uses_native_responses(&official, "openai"),
        cfg!(target_arch = "aarch64")
    );
    assert!(!uses_native_responses(&official, "other-provider"));

    let untrusted = model_types::ApiInfo {
        url: "https://example.invalid/v1/responses".into(),
        ..official.clone()
    };
    assert!(!uses_native_responses(&untrusted, "openai"));

    let chat = model_types::ApiInfo { adapter: "openai".into(), ..official };
    assert!(!uses_native_responses(&chat, "openai"));
}

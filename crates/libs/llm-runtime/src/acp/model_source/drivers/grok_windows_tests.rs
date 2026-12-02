use model_protocols::ModelProtocol;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_grok_keeps_both_model_sources_gated() {
    let capabilities = super::super::capabilities("grok");
    for source in [Source::SessionModel, Source::CliLocal] {
        assert!(capabilities.contains(&Capability::Unsupported {
            source,
            reason: Reason::UnsupportedCli,
        }));
    }
}

#[test]
fn windows_grok_client_protocol_stays_chat_for_responses_upstream() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai-responses".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    };
    assert_eq!(super::super::source_protocol("grok", &api).unwrap(), ModelProtocol::Chat);
}

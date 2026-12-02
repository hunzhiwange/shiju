use super::super::{capabilities, source_protocol};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_goose_keeps_chat_as_the_client_protocol() {
    for (id, adapter, url) in [
        ("fixture-goose-model", "openai-compatible", "https://example.invalid/v1/chat/completions"),
        ("gpt-6.1-sol", "openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api =
            ApiInfo { id: id.into(), adapter: adapter.into(), url: url.into(), protocols: None };
        assert_eq!(source_protocol("goose", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn windows_goose_keeps_both_sources_gated_without_a_safe_runtime() {
    let advertised = capabilities("goose");
    for source in [Source::SessionModel, Source::CliLocal] {
        assert!(
            advertised
                .contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
    }
}

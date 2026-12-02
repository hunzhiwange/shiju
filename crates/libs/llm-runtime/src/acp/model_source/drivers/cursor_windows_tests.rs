use super::super::{capabilities, source_protocol};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_cursor_uses_chat_for_each_upstream_protocol() {
    for (id, adapter, url) in [
        ("fixture-cursor-model", "openai-compatible", "https://example.invalid/v1/chat/completions"),
        ("gpt-6.1-sol", "openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api =
            ApiInfo { id: id.into(), adapter: adapter.into(), url: url.into(), protocols: None };
        assert_eq!(source_protocol("cursor", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn windows_cursor_keeps_both_model_sources_gated_with_only_candidate_artifacts() {
    let advertised = capabilities("cursor");
    for source in [Source::SessionModel, Source::CliLocal] {
        assert!(
            advertised
                .contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
    }
}

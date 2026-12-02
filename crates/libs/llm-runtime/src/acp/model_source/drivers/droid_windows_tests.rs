use super::super::{capabilities, source_protocol};
use model_protocols::ModelProtocol;
use model_transport::routing_selection::configured_api_protocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_droid_uses_chat_for_both_upstream_protocols() {
    for (id, adapter, url, upstream) in [
        (
            "fixture-droid-chat",
            "openai-compatible",
            "https://example.invalid/v1/chat/completions",
            ModelProtocol::Chat,
        ),
        (
            "gpt-6.1-sol",
            "openai-responses",
            "https://example.invalid/v1/responses",
            ModelProtocol::Responses,
        ),
    ] {
        let api = ApiInfo {
            id: id.into(),
            adapter: adapter.into(),
            url: url.into(),
            protocols: None,
        };
        assert_eq!(configured_api_protocol(&api).unwrap(), upstream);
        assert_eq!(source_protocol("droid", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn windows_droid_keeps_both_model_sources_gated() {
    let advertised = capabilities("droid");
    for source in [Source::SessionModel, Source::CliLocal] {
        assert!(advertised.contains(&Capability::Unsupported {
            source,
            reason: Reason::UnsupportedCli,
        }));
    }
}

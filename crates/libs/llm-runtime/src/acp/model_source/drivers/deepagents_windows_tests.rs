use super::super::{capabilities, source_protocol};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_deepagents_uses_chat_for_both_connection_protocols() {
    for (id, adapter, url) in [
        (
            "fixture-deepagents-chat",
            "openai-compatible",
            "https://example.invalid/v1/chat/completions",
        ),
        ("gpt-6.1-sol", "openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api =
            ApiInfo { id: id.into(), adapter: adapter.into(), url: url.into(), protocols: None };
        assert_eq!(source_protocol("deepagents", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn windows_deepagents_requires_a_reviewed_artifact_for_both_model_sources() {
    let advertised = capabilities("deepagents");
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(
            advertised
                .contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
        let error = acp_agent_registry::verify_windows_acp_launch(
            "deepagents",
            "deepagents-acp",
            &[],
            session_model,
        )
        .unwrap_err();
        assert_eq!(error, "当前 Windows 架构暂无受审 ACP 托管制品");
    }
}

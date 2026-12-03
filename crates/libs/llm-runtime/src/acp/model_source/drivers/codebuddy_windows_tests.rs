use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_codebuddy_client_protocol_is_chat_for_both_upstreams() {
    for (adapter, path) in [
        ("openai-compatible", "chat/completions"),
        ("openai-responses", "responses"),
    ] {
        let api = ApiInfo {
            id: "fixture-codebuddy-chat".into(),
            adapter: adapter.into(),
            url: format!("https://example.invalid/v1/{path}"),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("codebuddy", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn windows_codebuddy_install_recipe_keeps_unverified_model_sources_gated() {
    let capabilities = super::super::capabilities("codebuddy");
    let args = ["--acp".into()];
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(capabilities.contains(&Capability::Unsupported {
            source,
            reason: Reason::UnsupportedCli,
        }));
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch("codebuddy", "codebuddy", &args, session_model)
                .unwrap_err(),
            "Windows ACP has no reviewed launch for the selected model source"
        );
    }
}

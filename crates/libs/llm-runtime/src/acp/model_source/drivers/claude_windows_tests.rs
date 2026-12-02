use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_claude_keeps_messages_as_the_client_protocol() {
    for (adapter, url) in [
        ("anthropic", "https://example.invalid/v1"),
        ("openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api = ApiInfo {
            id: "fixture-claude-model".into(),
            url: url.into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(
            super::super::source_protocol("claude", &api).unwrap(),
            ModelProtocol::Messages
        );
    }
}

#[test]
fn windows_claude_requires_a_reviewed_artifact_for_both_model_sources() {
    let capabilities = super::super::capabilities("claude");
    let args = ["-y".into(), "@agentclientprotocol/claude-agent-acp@0.26.0".into()];
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(capabilities.contains(&Capability::Unsupported {
            source,
            reason: Reason::UnsupportedCli,
        }));
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch("claude", "npx", &args, session_model)
                .unwrap_err(),
            "当前 Windows 架构暂无受审 ACP 托管制品"
        );
    }
    assert_eq!(acp_agent_registry::reviewed_agent_command("claude").unwrap(), None);
}

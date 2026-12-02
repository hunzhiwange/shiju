use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_claude_managed_source_is_gated_in_discovery_and_launch() {
    let capabilities = super::super::capabilities("claude");
    assert!(capabilities.contains(&Capability::Supported { source: Source::CliLocal }));
    assert!(capabilities.contains(&Capability::Unsupported {
        source: Source::SessionModel,
        reason: Reason::UnsupportedCli,
    }));
    let error = model_source::validate_linux_session_model_target("claude").unwrap_err();
    assert_eq!(error.to_string(), "claude: no verified Linux session_model launch");
}

#[test]
fn acp_linux_claude_keeps_messages_as_the_client_protocol() {
    for (adapter, url) in [
        ("anthropic", "https://example.invalid/v1"),
        ("openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api = model_types::ApiInfo {
            id: "fixture-model".into(),
            url: url.into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(
            super::super::source_protocol("claude", &api).unwrap(),
            model_protocols::ModelProtocol::Messages
        );
    }
}

#[test]
fn acp_linux_claude_selected_mounts_require_separate_linux_review() {
    for agent in ["claude", "claude code"] {
        assert!(skill_mounts::validate(agent, false).is_ok());
        assert!(skill_mounts::validate(agent, true).is_err());
        for source in [Source::CliLocal, Source::SessionModel] {
            assert!(request::validate_linux_session_mcp(agent, source, false).is_ok());
            assert!(request::validate_linux_session_mcp(agent, source, true).is_err());
        }
    }
}

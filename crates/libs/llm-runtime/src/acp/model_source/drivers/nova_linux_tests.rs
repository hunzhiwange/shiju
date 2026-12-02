use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_nova_candidate_is_not_a_reviewed_host_entry() {
    assert!(acp_agent_registry::reviewed_agent_command("nova").unwrap().is_none());
    assert!(acp_agent_registry::verify_reviewed_agent_executable("nova", "/usr/bin/nova").is_err());
    assert_eq!(
        super::super::capabilities("nova"),
        [
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
    let error =
        super::super::super::verify_session_model_launch("nova", "/usr/bin/nova", &["acp".into()])
            .unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
}

#[test]
fn acp_linux_nova_keeps_messages_protocol_with_responses_model() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai-responses".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    };
    assert_eq!(
        super::super::source_protocol("nova", &api).unwrap(),
        model_protocols::ModelProtocol::Messages
    );
}

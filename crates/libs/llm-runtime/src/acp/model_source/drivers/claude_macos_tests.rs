use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_macos_claude_keeps_messages_as_the_client_protocol() {
    for adapter in ["anthropic", "openai-responses"] {
        let api = ApiInfo {
            id: "claude-bound-fixture".into(),
            url: "http://127.0.0.1:1/v1".into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("claude", &api).unwrap(), ModelProtocol::Messages);
    }
}

#[test]
fn acp_macos_claude_keeps_session_model_limited_to_apple_silicon() {
    let managed = if cfg!(target_arch = "aarch64") {
        Capability::Supported { source: Source::SessionModel }
    } else {
        Capability::Unsupported { source: Source::SessionModel, reason: Reason::UnsupportedCli }
    };
    assert_eq!(
        super::super::capabilities("claude"),
        vec![managed, Capability::Supported { source: Source::CliLocal }]
    );
}

#[test]
fn acp_macos_claude_bound_openai_responses_uses_the_converted_sdk_profile() {
    use agent_config::schema::AcpAgentConfig;
    use model_transport::RelayIdentity;

    let config = AcpAgentConfig { command: "claude-agent-acp".into(), ..Default::default() };
    let identity = RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:claude".into(),
        provider: "openai".into(),
        model: "selected-model".into(),
        generation: 0,
    };
    let mut profile = super::AcpLaunchProfile::new(&config, identity).unwrap();
    profile.model_api = Some(ApiInfo {
        id: "selected-model".into(),
        url: "https://api.openai.com/v1".into(),
        adapter: "openai-responses".into(),
        protocols: None,
    });
    profile.model_supports_reasoning = true;
    profile.model_supports_tool_call = true;
    let endpoint = "http://127.0.0.1:12345";
    assert!(super::configure(&mut profile, endpoint).is_err());

    profile.model_has_connection = true;
    super::configure(&mut profile, endpoint).unwrap();
    let env = &profile.config().env;
    assert_eq!(env["VW_ACP_CLAUDE_NATIVE_MESSAGES"], "0");
    assert_eq!(env["CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS"], "1");
    assert_eq!(env["MAX_THINKING_TOKENS"], "0");
}

use super::{AcpLaunchProfile, configure};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_junie_keeps_both_model_sources_gated() {
    assert_eq!(
        super::super::capabilities("junie"),
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Unsupported {
                source: Source::CliLocal,
                reason: Reason::UnsupportedCli,
            },
        ]
    );
}

#[test]
fn windows_junie_responses_model_keeps_chat_client_protocol() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    };
    assert_eq!(
        super::super::source_protocol("junie", &api).unwrap(),
        model_protocols::ModelProtocol::Chat
    );
}

#[test]
fn windows_junie_rejects_the_stock_launcher_before_writing_model_credentials() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "junie.exe".into(),
        args: vec!["--acp=true".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:junie".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    let mut profile = AcpLaunchProfile::new(&config, identity).unwrap();
    profile.model_supports_tool_call = true;

    let error = configure(&mut profile, "http://127.0.0.1:12345/", r"C:\workspace").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Junie session_model requires reviewed Windows isolation for the ACP and MCP processes"
    );
    assert!(!profile.directory().join("junie.json").exists());
    assert!(!profile.config().env.contains_key("SHIJU_JUNIE_CONFIG"));
    assert!(profile.session_model_id.is_none());
}

use super::*;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_stakpak_rejects_both_model_sources_in_selection() {
    assert_eq!(
        super::super::capabilities("stakpak"),
        [
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Unsupported {
                source: Source::CliLocal,
                reason: Reason::UnsupportedCli,
            },
        ],
    );
}

#[test]
fn windows_stakpak_keeps_chat_wire_for_both_connection_protocols() {
    for (id, url) in [
        ("stakpak-chat-fixture", "https://example.invalid/v1/chat/completions"),
        ("gpt-6.1-sol", "https://example.invalid/v1/responses"),
    ] {
        let api = model_types::ApiInfo {
            id: id.into(),
            adapter: "openai".into(),
            url: url.into(),
            protocols: None,
        };
        assert_eq!(
            super::super::source_protocol("stakpak", &api).unwrap(),
            model_protocols::ModelProtocol::Chat,
        );
    }
}

#[test]
fn windows_stakpak_refuses_to_prepare_a_relay_for_the_unpatched_executable() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "stakpak.exe".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:stakpak".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    let mut profile = AcpLaunchProfile::new_for_agent("stakpak", &config, identity).unwrap();
    let error = configure(&mut profile, "http://127.0.0.1:12345/", r"C:\workspace").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Stakpak session_model requires reviewed Windows isolation for the ACP and MCP processes"
    );
    assert!(!profile.directory().join(".stakpak").exists());
    assert!(!profile.config().env.contains_key("SHIJU_STAKPAK_RUNTIME"));
    assert!(profile.session_model_id.is_none());
}

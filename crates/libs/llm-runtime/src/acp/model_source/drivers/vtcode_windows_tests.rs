use super::{AcpLaunchProfile, configure};
use agent_config::schema::AcpAgentConfig;
use model_transport::RelayIdentity;

#[test]
fn windows_vtcode_driver_rejects_before_writing_launch_state() {
    // Exercise the driver directly with an existing DACL-backed profile.
    let mut profile = AcpLaunchProfile::new_for_agent(
        "glm-acp-agent",
        &AcpAgentConfig {
            command: "vtcode.exe".into(),
            args: vec!["acp".into()],
            ..Default::default()
        },
        RelayIdentity {
            tenant: Default::default(),
            project: "project".into(),
            session: "vtcode-windows-rejected".into(),
            provider: "provider".into(),
            model: "model".into(),
            generation: 0,
        },
    )
    .unwrap();
    profile.model_supports_tool_call = true;
    let initial_config = profile.config().clone();
    let state = tempfile::tempdir().unwrap();
    profile.state_root = Some(state.path().to_path_buf());

    let error = configure(&mut profile, "http://127.0.0.1:12345", "unused").unwrap_err();
    assert_eq!(
        error.to_string(),
        "VT Code session_model requires a reviewed Windows isolated launch and relay"
    );
    assert_eq!(std::fs::read_dir(profile.directory()).unwrap().count(), 0);
    assert_eq!(profile.config().env, initial_config.env);
    assert_eq!(profile.config().command, initial_config.command);
    assert_eq!(profile.config().args, initial_config.args);
    assert!(profile.session_model_id.is_none());
    assert_eq!(std::fs::read_dir(state.path()).unwrap().count(), 0);
    let directory = profile.directory().to_path_buf();
    drop(profile);
    assert!(!directory.exists());
}

#[test]
fn windows_vtcode_rejects_both_sources_before_model_resolution() {
    use crate::acp::source_selection::validate_source_capability;
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceRejectionReason as Reason,
    };

    assert_eq!(acp_agent_registry::windows_acp_model_sources("vtcode"), (false, false));
    let capabilities = super::super::capabilities("vtcode");
    for source in [Source::SessionModel, Source::CliLocal] {
        assert_eq!(validate_source_capability(&capabilities, source), Err(Reason::UnsupportedCli));
    }
}

#[test]
fn windows_vtcode_chat_wire_is_independent_of_selected_upstream() {
    for (adapter, url) in [
        ("openai-compatible", "https://example.invalid/v1/chat/completions"),
        ("openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api = model_types::ApiInfo {
            id: "selected-model".into(),
            adapter: adapter.into(),
            url: url.into(),
            protocols: None,
        };
        assert_eq!(
            super::super::source_protocol("vtcode", &api).unwrap(),
            model_protocols::ModelProtocol::Chat
        );
    }
}

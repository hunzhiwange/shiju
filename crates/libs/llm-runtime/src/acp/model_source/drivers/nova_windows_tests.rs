use super::*;

#[test]
fn windows_nova_rejects_model_binding_before_writing_relay_config() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "nova.exe".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:nova".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    // GLM supplies the shared DACL-verified profile used to exercise this driver.
    let mut profile = AcpLaunchProfile::new_for_agent("glm-acp-agent", &config, identity).unwrap();
    let initial_env = profile.config().env.clone();

    let error = configure(&mut profile, "http://127.0.0.1:12345/").unwrap_err();

    assert_eq!(error.to_string(), WINDOWS_RUNTIME_UNAVAILABLE);
    assert_eq!(profile.config().env, initial_env);
    assert!(profile.session_model_id.is_none());
    assert!(!profile.directory().join("nova-model.json").exists());
}

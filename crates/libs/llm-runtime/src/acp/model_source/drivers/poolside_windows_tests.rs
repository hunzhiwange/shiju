use super::*;

#[test]
fn windows_poolside_rejects_unreviewed_launch_before_injecting_relay_configuration() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "pool.exe".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:poolside".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    // GLM is the only Windows profile constructor using the private DACL path today.
    let mut profile = AcpLaunchProfile::new_for_agent("glm-acp-agent", &config, identity).unwrap();
    let original_env = profile.config().env.clone();
    let error = configure(&mut profile, "http://127.0.0.1:12345/").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Poolside session_model requires a reviewed Windows Docker and host isolation launcher"
    );
    assert_eq!(profile.config().env, original_env);
    assert!(profile.session_model_id.is_none());
}

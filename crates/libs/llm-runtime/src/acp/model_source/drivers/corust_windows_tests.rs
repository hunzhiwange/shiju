use super::*;

#[test]
fn windows_corust_agent_rejects_private_relay_before_writing_configuration() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "corust-agent-acp.exe".into(),
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:corust-agent".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    // The shared Windows allocator currently permits only GLM. Supply a profile
    // from that allocator to exercise Corust's own guard independently.
    let mut profile = AcpLaunchProfile::new_for_agent("glm-acp-agent", &config, identity).unwrap();
    let error = configure(&mut profile, "http://127.0.0.1:12345/", r"C:\workspace").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Corust session_model requires reviewed Windows isolation for its native and MCP processes"
    );
    assert!(!profile.directory().join("corust").exists());
    assert!(!profile.directory().join("corust-launch.json").exists());
    assert!(!profile.config().env.contains_key("SHIJU_CORUST_LAUNCH"));
    assert!(profile.session_model_id.is_none());
}

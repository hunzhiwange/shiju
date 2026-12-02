use super::{AcpLaunchProfile, configure};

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

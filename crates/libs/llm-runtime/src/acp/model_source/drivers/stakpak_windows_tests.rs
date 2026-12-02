use super::*;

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
    let mut profile = AcpLaunchProfile::new(&config, identity).unwrap();
    let error = configure(&mut profile, "http://127.0.0.1:12345/", r"C:\workspace").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Stakpak session_model requires reviewed Windows isolation for the ACP and MCP processes"
    );
    assert!(!profile.directory().join(".stakpak").exists());
    assert!(!profile.config().env.contains_key("SHIJU_STAKPAK_RUNTIME"));
    assert!(profile.session_model_id.is_none());
}

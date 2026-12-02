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
    let environment = profile.config().env.clone();

    let error = configure(&mut profile, "http://127.0.0.1:12345", "unused").unwrap_err();
    assert_eq!(
        error.to_string(),
        "VT Code session_model requires a reviewed Windows isolated launch and relay"
    );
    assert_eq!(std::fs::read_dir(profile.directory()).unwrap().count(), 0);
    assert_eq!(profile.config().env, environment);
    assert!(profile.session_model_id.is_none());
}

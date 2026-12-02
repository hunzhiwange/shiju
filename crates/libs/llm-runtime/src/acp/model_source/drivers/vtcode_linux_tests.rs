use super::{AcpLaunchProfile, configure};
use agent_config::schema::AcpAgentConfig;
use model_transport::RelayIdentity;

#[test]
fn acp_linux_vtcode_unreviewed_launch_creates_no_model_config_or_sandbox() {
    let mut profile = AcpLaunchProfile::new_for_agent(
        "vtcode",
        &AcpAgentConfig {
            command: "/unreviewed/vtcode".into(),
            args: vec!["acp".into()],
            ..Default::default()
        },
        RelayIdentity {
            tenant: Default::default(),
            project: "project".into(),
            session: "vtcode-linux-rejected".into(),
            provider: "provider".into(),
            model: "model".into(),
            generation: 0,
        },
    )
    .unwrap();
    profile.model_supports_tool_call = true;
    let environment = profile.config().env.clone();

    let error = configure(&mut profile, "http://127.0.0.1:1", "/unused").unwrap_err();
    assert_eq!(error.to_string(), "No reviewed managed ACP executable for this Linux agent");
    assert_eq!(std::fs::read_dir(profile.directory()).unwrap().count(), 0);
    assert_eq!(profile.config().env, environment);
    assert!(profile.vtcode_linux_sandbox.is_none());
    assert!(profile.session_model_id.is_none());
}

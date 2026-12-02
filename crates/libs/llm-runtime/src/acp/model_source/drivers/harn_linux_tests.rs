use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::AcpModelSource;

#[test]
fn acp_linux_harn_rejects_unreviewed_managed_launch() {
    let error = model_source::verify_session_model_launch("harn", "/private/harn", &[])
        .unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
}

#[test]
fn acp_linux_harn_rejects_unreviewed_skill_and_mcp_selection() {
    assert!(skill_mounts::validate("harn", true).is_err());
    assert!(skill_mounts::validate("harn", false).is_ok());
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(request::validate_linux_session_mcp("harn", source, true).is_err());
        assert!(request::validate_linux_session_mcp("harn", source, false).is_ok());
    }
}

#[test]
fn acp_linux_harn_direct_driver_rejects_before_creating_private_relay_files() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "/private/harn".into(),
        ..Default::default()
    };
    let mut profile = super::AcpLaunchProfile::new(
        &config,
        model_transport::RelayIdentity {
            tenant: Default::default(),
            project: "project".into(),
            session: "session:harn".into(),
            provider: "provider".into(),
            model: "selected-model".into(),
            generation: 0,
        },
    )
    .unwrap();
    let error = super::configure(&mut profile, "http://127.0.0.1:12345", "/workspace")
        .unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
    for name in ["providers.toml", "agent.harn", "state"] {
        assert!(!profile.directory().join(name).exists());
    }
    assert!(!profile.config().env.contains_key("SHIJU_HARN_RELAY_TOKEN"));
}

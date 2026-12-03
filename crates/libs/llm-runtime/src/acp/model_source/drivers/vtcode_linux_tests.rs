use super::{AcpLaunchProfile, configure};
use agent_config::schema::AcpAgentConfig;
use model_transport::RelayIdentity;

#[test]
fn acp_linux_vtcode_readonly_config_enables_acp_without_host_environment() {
    let bearer = "a".repeat(64);
    let config = super::linux_request_config(
        &bearer,
        "providers_whitelist = [\"selected-provider\"]\n[agent]\ndefault_model = \"selected\"\n",
    );
    assert!(config.starts_with(&format!("# shiju-relay-bearer = {bearer}\n")));
    let parsed: toml::Value = toml::from_str(&config).unwrap();
    assert_eq!(parsed["acp"]["enabled"].as_bool(), Some(true));
    assert_eq!(parsed["acp"]["zed"]["enabled"].as_bool(), Some(true));
    assert_eq!(parsed["acp"]["zed"]["transport"].as_str(), Some("stdio"));
    assert_eq!(parsed["agent"]["default_model"].as_str(), Some("selected"));
    assert_eq!(parsed["providers_whitelist"][0].as_str(), Some("selected-provider"));
}

#[test]
fn acp_linux_vtcode_rejects_session_model_but_preserves_cli_local() {
    use crate::acp::source_selection::validate_source_capability;
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceRejectionReason as Reason,
    };

    // Stock CLI installation must not publish the unreviewed managed candidate.
    assert!(super::super::linux_driver("vtcode").is_none());
    let capabilities = super::super::capabilities("vtcode");
    assert_eq!(
        validate_source_capability(&capabilities, Source::SessionModel),
        Err(Reason::UnsupportedCli)
    );
    assert_eq!(validate_source_capability(&capabilities, Source::CliLocal), Ok(()));
}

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
    assert_eq!(error.to_string(), "No matching reviewed host ACP executable for this Linux target");
    assert_eq!(std::fs::read_dir(profile.directory()).unwrap().count(), 0);
    assert_eq!(profile.config().env, environment);
    assert!(profile.vtcode_linux_sandbox.is_none());
    assert!(profile.session_model_id.is_none());
}

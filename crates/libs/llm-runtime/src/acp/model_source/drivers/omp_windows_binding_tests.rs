use super::*;

fn profile(session: &str) -> AcpLaunchProfile {
    let config = agent_config::schema::AcpAgentConfig {
        command: "omp.exe".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: session.into(),
        provider: "provider".into(),
        model: "exact-model".into(),
        generation: 0,
    };
    let mut profile = AcpLaunchProfile::new_for_agent("omp", &config, identity).unwrap();
    profile.model_supports_tool_call = true;
    profile
}

#[test]
fn windows_omp_binding_keeps_stock_and_missing_native_artifacts_out_of_lpac() {
    let profile = profile("session:omp");
    assert!(validate(&profile).is_err());
    assert!(profile.omp_windows_session.is_none());
    assert!(profile.relay_address().is_none());
    assert!(!profile.directory().join(".omp").exists());
}

#[test]
fn windows_omp_binding_rejects_another_agent_before_artifact_lookup() {
    let profile = profile("session:other");
    assert_eq!(
        validate(&profile).unwrap_err().to_string(),
        "Invalid Windows Omp model-only launch"
    );
}

#[test]
fn windows_omp_binding_requires_a_tool_capable_selected_model() {
    let mut profile = profile("session:omp");
    profile.model_supports_tool_call = false;
    assert_eq!(
        validate(&profile).unwrap_err().to_string(),
        "Invalid Windows Omp model-only launch"
    );
}

#[test]
fn windows_omp_bootstrap_uses_selected_alias_without_credentials_or_tools() {
    let profile = profile("session:omp");
    let config = configuration(&profile).unwrap();
    assert_eq!(config["model"], "exact-model");
    assert_eq!(config.as_object().unwrap().len(), 3);
    assert!(config["contextWindow"].as_u64().unwrap() > 0);
    assert!(config["maxTokens"].as_u64().unwrap() > 0);
    assert!(!config.to_string().contains(profile.binding.bearer_token()));
}

use super::*;

fn profile(session: &str) -> AcpLaunchProfile {
    let config = agent_config::schema::AcpAgentConfig {
        command: "mimo.exe".into(),
        args: vec!["acp".into(), "--pure".into()],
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
    let mut profile = AcpLaunchProfile::new_for_agent("mimo-code", &config, identity).unwrap();
    profile.model_supports_tool_call = true;
    profile
}

#[test]
fn windows_mimo_binding_keeps_stock_and_missing_native_artifacts_out_of_lpac() {
    let profile = profile("session:mimo-code");
    assert!(validate(&profile).is_err());
    assert!(profile.mimo_windows_session.is_none());
    assert!(profile.relay_address().is_none());
    assert!(!profile.directory().join(".mimo").exists());
}

#[test]
fn windows_mimo_binding_rejects_another_agent_before_artifact_lookup() {
    let profile = profile("session:other");
    assert_eq!(
        validate(&profile).unwrap_err().to_string(),
        "Invalid Windows Mimo model-only launch"
    );
}

#[test]
fn windows_mimo_binding_requires_a_tool_capable_selected_model() {
    let mut profile = profile("session:mimo-code");
    profile.model_supports_tool_call = false;
    assert_eq!(
        validate(&profile).unwrap_err().to_string(),
        "Invalid Windows Mimo model-only launch"
    );
}

#[test]
fn windows_mimo_bootstrap_uses_selected_alias_without_credentials_or_tools() {
    let profile = profile("session:mimo-code");
    let config = configuration(&profile).unwrap();
    assert_eq!(config["model"], "shiju-session/exact-model");
    assert_eq!(config["permission"]["*"], "deny");
    assert_eq!(config["agent"]["build"]["tool_allowlist"], serde_json::json!([]));
    assert_eq!(config["agent"]["plan"]["tool_allowlist"], serde_json::json!([]));
    assert!(!config.to_string().contains(profile.binding.bearer_token()));
    assert_eq!(config["mcp"], serde_json::json!({}));
}

#[test]
fn windows_mimo_bootstrap_only_exposes_explicit_private_tools_with_ask_policy() {
    let profile = profile("session:mimo-code");
    let mut channel = MimoToolChannel {
        catalog: Arc::new(std::collections::BTreeSet::from(["mcp__reviewed__lookup".into()])),
        definitions: Arc::new(vec![serde_json::json!({"service":"reviewed", "tool":"lookup",
            "description":"Selected lookup", "inputSchema":{"type":"object"}})]),
        dispatch: Arc::new(|_| Box::pin(async { Err(()) })),
    };
    let value = bootstrap(&profile, Some(&channel)).unwrap();
    assert_eq!(value["requestIdentity"], profile.config().env[REFERENCE_ENV]);
    assert_eq!(value["config"]["permission"]["*"], "deny");
    assert_eq!(value["config"]["permission"]["mcp__reviewed__lookup"], "ask");
    for mode in ["build", "plan"] {
        assert_eq!(value["config"]["agent"][mode]["tool_allowlist"], serde_json::json!(["mcp__reviewed__lookup"]));
    }
    assert_eq!(value["tools"][0]["inputSchema"], serde_json::json!({"type":"object"}));
    channel.catalog = Arc::new(Default::default());
    assert!(bootstrap(&profile, Some(&channel)).is_err());
}

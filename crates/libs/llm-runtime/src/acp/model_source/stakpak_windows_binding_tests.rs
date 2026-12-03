use super::*;

fn profile(session: &str) -> AcpLaunchProfile {
    let config = agent_config::schema::AcpAgentConfig {
        command: "stakpak.exe".into(),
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
    let mut profile = AcpLaunchProfile::new_for_agent("stakpak", &config, identity).unwrap();
    profile.model_supports_tool_call = true;
    profile
}

#[test]
fn windows_stakpak_binding_keeps_stock_and_missing_native_artifacts_out_of_lpac() {
    let profile = profile("session:stakpak");
    assert!(validate(&profile).is_err());
    assert!(profile.stakpak_windows_session.is_none());
    assert!(profile.relay_address().is_none());
    assert!(!profile.directory().join(".stakpak").exists());
}

#[test]
fn windows_stakpak_binding_rejects_another_agent_before_artifact_lookup() {
    let profile = profile("session:other");
    assert_eq!(
        validate(&profile).unwrap_err().to_string(),
        "Invalid Windows Stakpak model-only launch"
    );
}

#[test]
fn windows_stakpak_binding_requires_a_tool_capable_selected_model() {
    let mut profile = profile("session:stakpak");
    profile.model_supports_tool_call = false;
    assert_eq!(
        validate(&profile).unwrap_err().to_string(),
        "Invalid Windows Stakpak model-only launch"
    );
}

#[test]
fn windows_stakpak_binding_bootstrap_exposes_only_the_current_host_model_and_observes_revocation() {
    let fixture = profile("session:stakpak");
    assert_eq!(
        describe_model(&fixture.binding).unwrap(),
        serde_json::json!({"model":"exact-model","protocol":"chat","tools":false,"mcp":false,"skills":false})
    );
    fixture.binding.revoke();
    assert!(describe_model(&fixture.binding).is_err());
    assert!(describe_model(&profile("session:other").binding).is_err());
}

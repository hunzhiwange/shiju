use super::*;

fn profile() -> AcpLaunchProfile {
    let config = agent_config::schema::AcpAgentConfig {
        command: "junie.exe".into(),
        args: vec!["--acp=true".into()],
        ..Default::default()
    };
    let mut profile = AcpLaunchProfile::new_for_agent(
        "junie",
        &config,
        model_transport::RelayIdentity {
            tenant: Default::default(),
            project: "project".into(),
            session: "session:junie".into(),
            provider: "provider".into(),
            model: "provider/model".into(),
            generation: 0,
        },
    )
    .unwrap();
    profile.model_supports_tool_call = true;
    profile
}

#[test]
fn windows_junie_stages_official_custom_model_and_private_state() {
    let workspace = tempfile::tempdir().unwrap();
    let mut profile = profile();
    stage(&mut profile, "http://127.0.0.1:32101/", workspace.path()).unwrap();
    let model: serde_json::Value = serde_json::from_slice(
        &std::fs::read(profile.directory().join("models/shiju.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(model["id"], "provider/model");
    assert_eq!(model["baseUrl"], "http://127.0.0.1:32101/v1/chat/completions");
    assert_eq!(model["apiType"], "OpenAICompletion");
    assert!(model["apiKey"].as_str() == Some(profile.binding.bearer_token()));
    assert_eq!(profile.session_model_id.as_deref(), Some("v1:6:custom:custom:shiju"));
    assert_eq!(profile.config().args, ["--acp=true"]);
    assert!(profile.directory().join("state").is_dir());
    for path in ["junie.json", "models/shiju.json"] {
        let file = config_runtime_paths::windows_private_dir::open_credential_file(
            &profile.directory().join(path),
            false,
        )
        .unwrap();
        config_runtime_paths::windows_private_dir::verify_credential_file(&file).unwrap();
    }
    let directory = profile.directory().to_owned();
    let binding = profile.binding.clone();
    drop(profile);
    assert!(!binding.accepts(binding.bearer_token(), binding.identity()));
    assert!(!directory.exists());
}

#[test]
fn windows_junie_staging_rejects_redirects_before_creating_files() {
    let workspace = tempfile::tempdir().unwrap();
    for endpoint in [
        "http://localhost:32101",
        "https://127.0.0.1:32101",
        "http://127.0.0.1:0",
        "http://127.0.0.1:32101/path",
        "http://127.0.0.1:32101/?x=1",
        "http://user@127.0.0.1:32101",
    ] {
        let mut profile = profile();
        assert!(stage(&mut profile, endpoint, workspace.path()).is_err());
        assert_eq!(std::fs::read_dir(profile.directory()).unwrap().count(), 0);
    }
}

#[test]
fn windows_junie_staging_does_not_overwrite_an_existing_model() {
    let workspace = tempfile::tempdir().unwrap();
    let mut profile = profile();
    stage(&mut profile, "http://127.0.0.1:32101", workspace.path()).unwrap();
    let before = std::fs::read(profile.directory().join("models/shiju.json")).unwrap();
    assert!(stage(&mut profile, "http://127.0.0.1:32102", workspace.path()).is_err());
    assert!(std::fs::read(profile.directory().join("models/shiju.json")).unwrap() == before);
}

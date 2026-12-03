use super::*;

fn root() -> config_runtime_paths::windows_private_dir::PrivateTempDir {
    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    config_runtime_paths::windows_private_dir::PrivateTempDir::new_in(&parent, "gemini-binding-")
        .unwrap()
}

fn profile(root: &Path, project: &str, generation: u64) -> AcpLaunchProfile {
    let config = agent_config::schema::AcpAgentConfig {
        command: r"C:\reviewed\node.exe".into(),
        args: vec![r"C:\reviewed\bundle\gemini.js".into(), "--experimental-acp".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: project.into(),
        session: "session:gemini".into(),
        provider: "fixture".into(),
        model: "gemini-2.5-flash".into(),
        generation,
    };
    let mut profile = AcpLaunchProfile::new_for_agent("gemini", &config, identity).unwrap();
    profile.bind_state_root("gemini", root.into()).unwrap();
    profile
}

#[test]
fn windows_gemini_history_reuses_exact_identity_and_separates_project_and_generation() {
    let root = root();
    let a = profile(root.path(), "project-a", 0);
    let (path, guards) = history(&a).unwrap();
    fs::write(path.join("history"), b"saved").unwrap();
    let (same, _same_guards) = history(&profile(root.path(), "project-a", 0)).unwrap();
    assert_eq!(path, same);
    assert_eq!(fs::read(same.join("history")).unwrap(), b"saved");
    assert_ne!(path, history(&profile(root.path(), "project-b", 0)).unwrap().0);
    assert_ne!(path, history(&profile(root.path(), "project-a", 1)).unwrap().0);
    drop(guards);
}

#[test]
fn windows_gemini_history_rejects_inherited_dacl_before_session_creation() {
    let root = root();
    fs::create_dir(root.path().join("shiju-acp-gemini-history")).unwrap();
    assert!(history(&profile(root.path(), "project", 0)).is_err());
    assert_eq!(fs::read_dir(root.path().join("shiju-acp-gemini-history")).unwrap().count(), 0);
}

#[test]
fn windows_gemini_binding_preserves_admin_policy_and_revokes_only_request_material() {
    let root = root();
    let system = root.path().join("system");
    fs::create_dir(&system).unwrap();
    fs::write(system.join("system-defaults.json"), br#"{"security":{"folderTrust":{"enabled":true}},"tools":{"exclude":["run_shell_command"]}}"#).unwrap();
    fs::write(
        system.join("settings.json"),
        br#"{"security":{"enablePermanentToolApproval":false},"telemetry":{"enabled":false}}"#,
    )
    .unwrap();
    let mut launch = profile(root.path(), "project", 0);
    let base = launch.config().args.clone();
    configure_private(&mut launch, "http://127.0.0.1:12345", &system).unwrap();
    let value: Value = serde_json::from_slice(
        &fs::read(launch.directory().join("managed-settings.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(value["security"]["folderTrust"]["enabled"], true);
    assert_eq!(value["security"]["enablePermanentToolApproval"], false);
    assert_eq!(value["tools"]["exclude"][0], "run_shell_command");
    assert_eq!(value["modelConfigs"]["overrides"][0]["modelConfig"]["model"], "gemini-2.5-flash");
    assert_eq!(&launch.config().args[..2], base.as_slice());
    assert_eq!(launch.config().args[2], "--shiju-model-source");
    let token = launch.binding.bearer_token();
    assert!(!value.to_string().contains(token));
    assert!(!launch.config().args.iter().any(|value| value.contains(token)));
    let history = PathBuf::from(&launch.config().env["SHIJU_GEMINI_HISTORY_ROOT"]);
    let request = launch.directory().to_owned();
    let binding = launch.binding.clone();
    drop(launch);
    assert!(binding.cancelled().is_cancelled());
    assert!(!request.exists());
    assert!(history.is_dir());
}

#[test]
fn windows_gemini_admin_conflict_and_malformed_policy_create_no_history_or_config() {
    for (name, bytes) in [
        ("settings.json", br#"{"model":{"name":"other"}}"#.as_slice()),
        ("system-defaults.json", br#"{"security":{"auth":{"selectedType":"oauth-personal"}}}"#),
        ("settings.json", br#"{"modelConfigs":{}}"#),
        ("settings.json", br#"{"security":false}"#),
        ("settings.json", b"invalid"),
    ] {
        let root = root();
        let system = root.path().join("system");
        fs::create_dir(&system).unwrap();
        fs::write(system.join(name), bytes).unwrap();
        let mut launch = profile(root.path(), "project", 0);
        assert!(configure_private(&mut launch, "http://127.0.0.1:12345", &system).is_err());
        assert!(!root.path().join("shiju-acp-gemini-history").exists());
        assert!(!launch.directory().join("managed-settings.json").exists());
    }
}

#[test]
fn windows_gemini_unreviewed_launch_and_ambient_environment_are_rejected() {
    for args in [
        vec![],
        vec!["--experimental-acp".into()],
        vec![r"C:\other\gemini.js".into(), "--experimental-acp".into()],
        vec![
            r"C:\other\gemini.js".into(),
            "--experimental-acp".into(),
            "--approval-mode".into(),
            "yolo".into(),
        ],
    ] {
        assert!(verify_arguments("node.exe", &args).is_err());
    }
    let root = root();
    let mut config = agent_config::schema::AcpAgentConfig::default();
    config.env.insert("GEMINI_CLI_SYSTEM_SETTINGS_PATH".into(), "unreviewed".into());
    let identity = profile(root.path(), "project", 0).binding.identity().clone();
    assert!(AcpLaunchProfile::new_for_agent("gemini", &config, identity).is_err());
}

#[test]
#[ignore = "requires the formally installed managed Gemini runtime on native Windows x64"]
fn windows_gemini_installed_binding_uses_native_protocol_and_exact_managed_suffix() {
    let root = root();
    let (command, args) = acp_agent_registry::reviewed_agent_command("gemini").unwrap().unwrap();
    let mut launch = profile(root.path(), "project", 0);
    // Use the actual discovered installation rather than the synthetic unit fixture.
    let config =
        agent_config::schema::AcpAgentConfig { command, args: args.clone(), ..Default::default() };
    let identity = launch.binding.identity().clone();
    launch = AcpLaunchProfile::new_for_agent("gemini", &config, identity).unwrap();
    launch.bind_state_root("gemini", root.path().into()).unwrap();
    launch.model_api = Some(model_types::ApiInfo {
        id: "gemini-2.5-flash".into(),
        adapter: "google".into(),
        url: "http://127.0.0.1:12345/v1beta".into(),
        protocols: None,
    });
    launch.model_supports_tool_call = true;
    super::super::configure(&mut launch, "http://127.0.0.1:12345").unwrap();
    let mut expected = args;
    expected.push("--shiju-model-source".into());
    assert_eq!(launch.config().args, expected);
    assert!(launch.gemini_windows_state.is_some());
}

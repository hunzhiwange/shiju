use super::*;

fn profile() -> AcpLaunchProfile {
    profile_with_args(&["--acp"])
}

fn profile_with_args(args: &[&str]) -> AcpLaunchProfile {
    profile_for_session(args, "session")
}

fn profile_for_session(args: &[&str], session: &str) -> AcpLaunchProfile {
    let mut profile = AcpLaunchProfile::new(
        &agent_config::schema::AcpAgentConfig {
            command: "autohand".into(),
            args: args.iter().map(|arg| (*arg).into()).collect(),
            ..Default::default()
        },
        model_transport::RelayIdentity {
            tenant: Default::default(),
            project: "project".into(),
            session: session.into(),
            provider: "provider".into(),
            model: "selected-model".into(),
            generation: 0,
        },
    )
    .unwrap();
    profile.model_supports_tool_call = true;
    profile.model_supports_temperature = true;
    profile
}

#[test]
fn autohand_checks_direct_tool_launch_overrides() {
    let overrides = [
        "--set",
        "features.codeMode=false",
        "--set",
        "ui.completionReportEnabled=false",
    ];
    for prefix in [&["--acp"][..], &["-y", "autohand-cli@0.9.11", "--acp"][..]] {
        let mut args = prefix.to_vec();
        args.extend(overrides);
        let mut direct = profile_with_args(&args);
        autohand::configure(&mut direct, "http://127.0.0.1:12345", false).unwrap();
        assert_eq!(direct.config().args, args);

        args.extend(["--set", "openai.baseUrl=https://example.invalid"]);
        let mut unrelated = profile_with_args(&args);
        assert!(autohand::configure(&mut unrelated, "http://127.0.0.1:12345", false).is_err());
        assert!(!unrelated.directory().join("config.json").exists());
    }
}

#[test]
fn acp_linux_autohand_requires_the_paired_launch_overrides_in_order() {
    for args in [
        &["--acp", "--set", "features.codeMode=false"][..],
        &["--acp", "--set", "ui.completionReportEnabled=false"][..],
        &[
            "--acp",
            "--set",
            "ui.completionReportEnabled=false",
            "--set",
            "features.codeMode=false",
        ][..],
    ] {
        let mut profile = profile_with_args(args);
        assert!(autohand::configure(&mut profile, "http://127.0.0.1:12345", false).is_err());
        assert!(!profile.directory().join("config.json").exists());
    }
}

#[test]
fn autohand_temperature_exception_is_limited_to_the_subscription_route() {
    let endpoint = "http://127.0.0.1:12345";
    let mut profile = profile();
    profile.model_supports_temperature = false;
    assert!(autohand::configure(&mut profile, endpoint, false).is_err());
    assert!(!profile.directory().join("config.json").exists());
    profile.model_supports_tool_call = false;
    assert!(autohand::configure(&mut profile, endpoint, true).is_err());
    assert!(!profile.directory().join("config.json").exists());
    profile.model_supports_tool_call = true;
    autohand::configure(&mut profile, endpoint, true).unwrap();
}

#[test]
fn autohand_private_model_configuration_is_revoked() {
    let mut profile = profile();
    autohand::configure(&mut profile, "http://127.0.0.1:12345", false).unwrap();
    let path = profile.directory().to_owned();
    let value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path.join("config.json")).unwrap()).unwrap();
    assert_eq!(value["openai"]["model"], "selected-model");
    assert_eq!(value["openai"]["baseUrl"], "http://127.0.0.1:12345/v1");
    assert_eq!(value["openai"]["apiKey"], profile.binding.bearer_token());
    assert_eq!(profile.config().env["AUTOHAND_HOME"], path.to_string_lossy());
    let binding = profile.binding.clone();
    let token = binding.bearer_token().to_owned();
    drop(profile);
    assert!(!path.exists());
    assert!(!binding.accepts(&token, binding.identity()));
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn acp_macos_autohand_reuses_private_history_with_a_fresh_relay() {
    use std::os::unix::fs::MetadataExt;

    let root = tempfile::tempdir().unwrap();
    let launch = |port| {
        let mut profile = profile();
        profile.state_root = Some(root.path().to_path_buf());
        autohand::configure(&mut profile, &format!("http://127.0.0.1:{port}"), false).unwrap();
        profile
    };
    let first = launch(12345);
    let first_home = first.directory().to_path_buf();
    let sessions = std::fs::read_link(first_home.join("sessions")).unwrap();
    assert_eq!(sessions.metadata().unwrap().mode() & 0o777, 0o700);
    std::fs::write(sessions.join("history"), b"fixture history").unwrap();
    let first_binding = first.binding.clone();
    let first_token = first_binding.bearer_token().to_owned();
    drop(first);

    let second = launch(12346);
    assert!(!first_home.exists());
    assert!(!first_binding.accepts(&first_token, first_binding.identity()));
    assert!(!second.binding.accepts(&first_token, second.binding.identity()));
    let recovered = second.directory().join("sessions/history");
    assert_eq!(std::fs::read(recovered).unwrap(), b"fixture history");
    let config: serde_json::Value = serde_json::from_slice(
        &std::fs::read(second.directory().join("config.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(config["openai"]["baseUrl"], "http://127.0.0.1:12346/v1");
    assert_eq!(config["openai"]["apiKey"], second.binding.bearer_token());

    let mut unrelated = profile_for_session(&["--acp"], "unrelated-session");
    unrelated.state_root = Some(root.path().to_path_buf());
    autohand::configure(&mut unrelated, "http://127.0.0.1:12347", false).unwrap();
    assert!(!unrelated.directory().join("sessions/history").exists());

    std::fs::remove_dir_all(&sessions).unwrap();
    std::os::unix::fs::symlink(root.path(), &sessions).unwrap();
    let mut redirected = profile();
    redirected.state_root = Some(root.path().to_path_buf());
    assert!(autohand::configure(&mut redirected, "http://127.0.0.1:12348", false).is_err());
    assert!(!redirected.directory().join("config.json").exists());
}

#[test]
fn autohand_rejects_overrides_and_nonlocal_relays_before_publication() {
    for endpoint in
        ["https://example.com", "http://127.0.0.1:12345/v1", "http://user@127.0.0.1:12345"]
    {
        let mut profile = profile();
        assert!(autohand::configure(&mut profile, endpoint, false).is_err());
        assert!(!profile.directory().join("config.json").exists());
    }
    let original = profile();
    let mut config = original.config().clone();
    config.env.remove(super::super::profile::REFERENCE_ENV);
    config.env.insert("autohand_config".into(), "/untrusted".into());
    let mut conflicting =
        AcpLaunchProfile::new(&config, original.binding.identity().clone()).unwrap();
    conflicting.model_supports_tool_call = true;
    conflicting.model_supports_temperature = true;
    assert!(autohand::configure(&mut conflicting, "http://127.0.0.1:12345", false).is_err());
    assert!(!conflicting.directory().join("config.json").exists());
}

#[test]
fn autohand_selected_model_uses_chat_protocol() {
    let api = serde_json::from_value(serde_json::json!({
        "id": "fixture", "adapter": "openai", "url": "https://example.invalid/v1/chat/completions"
    }))
    .unwrap();
    assert_eq!(source_protocol("autohand", &api).unwrap(), model_protocols::ModelProtocol::Chat);
}

#[cfg(windows)]
#[test]
fn windows_autohand_keeps_chat_wire_protocol_for_responses_connections() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai-responses".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    };
    assert_eq!(
        source_protocol("autohand", &api).unwrap(),
        model_protocols::ModelProtocol::Chat
    );
}

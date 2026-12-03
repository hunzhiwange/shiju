use std::{fs, path::PathBuf};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

fn arguments() -> Vec<String> {
    ["acp", "--hostname", "127.0.0.1", "--port", "0", "--no-mdns"].map(str::to_owned).into()
}

#[test]
fn windows_opencode_rejects_unbound_and_overridden_http_listeners() {
    let expected = arguments();
    super::validate_launch_arguments(&expected).unwrap();
    let contract: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../acp-agent-registry/src/managed_runtime/windows/opencode.json"
    ))
    .unwrap();
    for arch in ["x86_64", "aarch64"] {
        assert_eq!(contract[arch]["args"], serde_json::json!(expected));
    }
    let mut cases = vec![vec![], vec!["acp".into()]];
    for (index, value) in [(2, "0.0.0.0"), (4, "4096"), (5, "--mdns")] {
        let mut args = expected.clone();
        args[index] = value.into();
        cases.push(args);
    }
    let mut duplicate = expected;
    duplicate.extend(["--hostname".into(), "0.0.0.0".into()]);
    cases.push(duplicate);
    for args in cases {
        assert!(super::validate_launch_arguments(&args).is_err());
    }
}

fn fixture() -> tempfile::TempDir {
    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    tempfile::tempdir_in(parent).unwrap()
}

#[test]
fn windows_opencode_private_state_reuses_protected_directory_without_losing_history() {
    let root = fixture();
    let state = root.path().join("state");
    super::private_directory(&state).unwrap();
    fs::write(state.join("history"), b"private fixture").unwrap();
    super::private_directory(&state).unwrap();
    assert_eq!(fs::read(state.join("history")).unwrap(), b"private fixture");
}

#[test]
fn windows_opencode_private_state_rejects_inherited_acl_without_repair() {
    let root = fixture();
    let state = root.path().join("state");
    fs::create_dir(&state).unwrap();
    fs::write(state.join("history"), b"unchanged").unwrap();
    assert!(super::private_directory(&state).is_err());
    assert!(super::private_directory(&state).is_err());
    assert_eq!(fs::read(state.join("history")).unwrap(), b"unchanged");
}

#[test]
fn windows_opencode_private_state_rejects_file_instead_of_directory() {
    let root = fixture();
    let state = root.path().join("state");
    fs::write(&state, b"unchanged").unwrap();
    assert!(super::private_directory(&state).is_err());
    assert_eq!(fs::read(state).unwrap(), b"unchanged");
}

#[test]
fn windows_opencode_model_sources_stay_closed_until_authenticated_host_and_policy_are_ready() {
    assert_eq!(acp_agent_registry::windows_acp_model_sources("opencode"), (false, false));
    let capabilities = super::super::capabilities("opencode");
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(
            capabilities
                .contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
    }
    for session_model in [false, true] {
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch(
                "opencode",
                "opencode.exe",
                &arguments(),
                session_model,
            )
            .unwrap_err(),
            "Windows ACP has no reviewed launch for the selected model source"
        );
    }
}

#[test]
fn windows_opencode_machine_policy_is_preserved_and_never_redirected() {
    let root = fixture();
    super::reject_windows_policy_at(root.path(), "opencode").unwrap();
    let policy = root.path().join("opencode");
    fs::create_dir(&policy).unwrap();
    super::reject_windows_policy_at(root.path(), "opencode").unwrap();
    for suffix in ["json", "jsonc"] {
        let file = policy.join(format!("opencode.{suffix}"));
        fs::write(&file, b"machine policy").unwrap();
        assert!(super::reject_windows_policy_at(root.path(), "opencode").is_err());
        assert_eq!(fs::read(&file).unwrap(), b"machine policy");
        fs::remove_file(file).unwrap();
    }
    assert!(super::reject_windows_policy_at(std::path::Path::new("relative"), "opencode").is_err());
    assert!(super::reject_windows_policy_at(root.path(), "other-agent").is_err());
}

#[test]
fn windows_opencode_profile_rejects_policy_and_loader_overrides_before_material_creation() {
    use std::collections::HashMap;
    for key in [
        "ProgramData",
        "programdata",
        "OPENCODE_CONFIG",
        "opencode_config",
        "OPENCODE_TEST_MANAGED_CONFIG_DIR",
        "XDG_DATA_HOME",
        "NODE_OPTIONS",
        "BUN_OPTIONS",
    ] {
        assert!(
            super::validate_windows_environment(&HashMap::from(
                [(key.into(), "untrusted".into()),]
            ))
            .is_err()
        );
    }
    super::validate_windows_environment(&HashMap::new()).unwrap();
}

#[test]
fn windows_opencode_private_profile_binds_selected_model_and_revokes_request_material() {
    const CHILD: &str = "SHIJU_TEST_OPENCODE_PROFILE_CHILD";
    if std::env::var_os(CHILD).is_none() {
        // Isolate ProgramData without mutating the parallel test runner's env.
        let policy_root = fixture();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("windows_opencode_private_profile_binds_selected_model_and_revokes_request_material")
            .env(CHILD, "1")
            .env("ProgramData", policy_root.path())
            .env_remove("OPENCODE_TEST_MANAGED_CONFIG_DIR")
            .status().unwrap();
        assert!(status.success());
        return;
    }
    use agent_config::schema::AcpAgentConfig;
    use config_runtime_paths::windows_private_dir::verify_credential_file;
    use model_transport::RelayIdentity;
    let root = fixture();
    let config =
        AcpAgentConfig { command: "opencode.exe".into(), args: arguments(), ..Default::default() };
    let mut previous = None;
    for session in ["first", "first", "second"] {
        let identity = RelayIdentity {
            tenant: Default::default(),
            project: "project".into(),
            session: session.into(),
            provider: "fixture".into(),
            model: "selected-model".into(),
            generation: 0,
        };
        let mut profile =
            super::AcpLaunchProfile::new_for_agent("opencode", &config, identity.clone()).unwrap();
        profile.bind_state_root("opencode", root.path().into()).unwrap();
        profile.model_api = Some(model_types::ApiInfo {
            id: "selected-model".into(),
            adapter: "openai-compatible".into(),
            url: "https://example.invalid/v1/chat/completions".into(),
            protocols: None,
        });
        super::configure(&mut profile, "http://127.0.0.1:12345").unwrap();
        let env = &profile.config().env;
        let file = PathBuf::from(&env["OPENCODE_CONFIG"]);
        verify_credential_file(&fs::File::open(&file).unwrap()).unwrap();
        let bytes = fs::read_to_string(&file).unwrap();
        assert!(!bytes.contains(profile.binding.bearer_token()));
        let settings: serde_json::Value = serde_json::from_str(&bytes).unwrap();
        assert_eq!(settings["model"], "session-provider/selected-model");
        assert_eq!(settings["small_model"], settings["model"]);
        assert_eq!(settings["enabled_providers"], serde_json::json!(["session-provider"]));
        assert_eq!(
            settings["provider"]["session-provider"]["options"]["apiKey"],
            "{env:VW_OPENCODE_RELAY_TOKEN}"
        );
        assert_eq!(
            settings["provider"]["session-provider"]["options"]["baseURL"],
            "http://127.0.0.1:12345/v1"
        );
        assert!(!env.contains_key("OPENCODE_SERVER_PASSWORD"));
        assert!(!config.env.contains_key("VW_OPENCODE_RELAY_TOKEN"));
        let data = PathBuf::from(&env["XDG_DATA_HOME"]);
        let history = data.join("history");
        if let Some(prior) = &previous {
            if session == "first" {
                assert_eq!(&data, prior);
                assert_eq!(fs::read(&history).unwrap(), b"session history");
            } else {
                assert_ne!(&data, prior);
                assert!(!history.exists());
            }
        }
        fs::write(&history, b"session history").unwrap();
        previous = Some(data);
        let directory = profile.directory().to_owned();
        let binding = profile.binding.clone();
        let token = binding.bearer_token().to_owned();
        assert!(binding.accepts(&token, &identity));
        drop(profile);
        assert!(!directory.exists());
        assert!(!file.exists());
        assert!(!binding.accepts(&token, &identity));
        assert!(history.is_file());
    }
}

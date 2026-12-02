use super::*;
use agent_config::schema::AcpAgentConfig;
use model_transport::RelayIdentity;

fn profile() -> AcpLaunchProfile {
    AcpLaunchProfile::new(
        &AcpAgentConfig {
            command: "qwen".into(),
            args: vec![
                "--acp".into(),
                "--experimental-skills".into(),
                "--approval-mode".into(),
                "yolo".into(),
            ],
            ..Default::default()
        },
        RelayIdentity {
            tenant: Default::default(),
            project: "qwen-test".into(),
            session: "isolated".into(),
            provider: "fixture".into(),
            model: "acp-fixture-primary".into(),
            generation: 0,
        },
    )
    .unwrap()
}

#[test]
fn acp_model_source_qwen_private_launch_revokes_credentials() {
    let mut launch = profile();
    configure(&mut launch, "http://127.0.0.1:12345").unwrap();
    let result = std::process::Command::new("python3")
        .args(["-c", "import os,sys; assert os.path.isdir(os.environ['QWEN_HOME']); assert os.environ['OPENAI_BASE_URL']=='http://127.0.0.1:12345/v1'; assert os.environ['OPENAI_API_KEY'] not in sys.argv; print('ISOLATED')"])
        .args(&launch.config().args).envs(&launch.config().env).output().unwrap();
    assert!(result.status.success());
    assert_eq!(result.stdout, b"ISOLATED\n");
    let directory = launch.directory().to_owned();
    let binding = launch.binding.clone();
    let token = binding.bearer_token().to_owned();
    drop(launch);
    assert!(!directory.exists());
    assert!(!binding.accepts(&token, binding.identity()));
}

#[test]
fn acp_model_source_qwen_conflicts_fail_before_config_publication() {
    for key in ["OPENAI_API_KEY", "qwen_home", "NODE_OPTIONS", "SHIJU_QWEN_MANAGED"] {
        let mut launch = profile();
        // A caller-controlled credential or configuration cannot take precedence.
        let mut config = launch.config().clone();
        config.env.remove(super::super::super::profile::REFERENCE_ENV);
        config.env.insert(key.into(), "conflict".into());
        launch = AcpLaunchProfile::new(&config, launch.binding.identity().clone()).unwrap();
        assert!(configure(&mut launch, "http://127.0.0.1:12345").is_err());
        assert!(!launch.directory().join("settings.json").exists());
    }
    for endpoint in
        ["https://example.com", "http://127.0.0.1:12345/v1", "http://user@127.0.0.1:12345"]
    {
        let mut launch = profile();
        assert!(configure(&mut launch, endpoint).is_err());
        assert!(!launch.directory().join("settings.json").exists());
    }
}

#[test]
fn acp_model_source_qwen_native_resume_arguments_are_rejected() {
    let launch = profile();
    let mut config = launch.config().clone();
    config.env.remove(super::super::super::profile::REFERENCE_ENV);
    config.args.extend(["--resume".into(), "native-session".into()]);
    let mut launch = AcpLaunchProfile::new(&config, launch.binding.identity().clone()).unwrap();
    assert!(configure(&mut launch, "http://127.0.0.1:12345").is_err());
    assert!(!launch.directory().join("settings.json").exists());
}

#[test]
fn acp_full_access_launch_qwen_managed_accepts_permission_neutral_registry_entry() {
    for args in
        [vec!["--acp".to_owned()], vec!["--acp".to_owned(), "--experimental-skills".to_owned()]]
    {
        let previous = profile();
        let mut config = previous.config().clone();
        config.env.remove(super::super::super::profile::REFERENCE_ENV);
        config.args = args.clone();
        let mut launch = AcpLaunchProfile::new(&config, previous.binding.identity().clone()).unwrap();
        configure(&mut launch, "http://127.0.0.1:12345").unwrap();
        assert_eq!(&launch.config().args[..args.len()], &args);
        assert!(!launch.config().args.iter().any(|arg| arg == "yolo"));
        assert!(launch.config().args.iter().any(|arg| arg == "--shiju-model-source"));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn qwen_macos_managed_chat_uses_one_selected_model_and_private_relay() {
    let mut launch = profile();
    launch.model_alias = "qwen3-coder-plus".into();
    launch.model_context_limit = 32768;
    launch.model_output_limit = 4096;
    configure(&mut launch, "http://127.0.0.1:12345").unwrap();

    let config = launch.config();
    let env = &config.env;
    let settings_bytes = std::fs::read(&env["QWEN_CODE_SYSTEM_SETTINGS_PATH"]).unwrap();
    let settings: serde_json::Value = serde_json::from_slice(&settings_bytes).unwrap();
    let provider = &settings["modelProviders"]["openai"][0];
    let generation: serde_json::Value =
        serde_json::from_str(&env["SHIJU_QWEN_GENERATION_CONFIG"]).unwrap();
    let alias = &env["OPENAI_MODEL"];
    let relay = &env["OPENAI_BASE_URL"];
    let token = launch.binding.bearer_token();

    assert!(alias.starts_with("shiju-"));
    assert_eq!(settings["security"]["auth"]["selectedType"], "openai");
    assert_eq!(settings["model"]["name"], alias.as_str());
    assert_eq!(provider["id"], alias.as_str());
    assert_eq!(provider["envKey"], "OPENAI_API_KEY");
    assert_eq!(relay, "http://127.0.0.1:12345/v1");
    assert_eq!(provider["baseUrl"], relay.as_str());
    assert!(env["OPENAI_API_KEY"] == token, "Qwen must receive the private relay token");
    assert_eq!(env["SHIJU_QWEN_MODEL_LOCK"], "qwen3-coder-plus");
    assert_eq!(generation["model"], alias.as_str());
    assert_eq!(
        provider["generationConfig"],
        serde_json::json!({
            "contextWindowSize": 32768,
            "samplingParams": {"max_tokens": 4096},
            "extra_body": {"model": "qwen3-coder-plus"},
        })
    );
    let mut provider_generation = provider["generationConfig"].clone();
    provider_generation["model"] = alias.as_str().into();
    assert_eq!(generation, provider_generation);
    assert!(!String::from_utf8(settings_bytes).unwrap().contains(token));
    assert!(config.args.iter().all(|arg| !arg.contains(token)));
}

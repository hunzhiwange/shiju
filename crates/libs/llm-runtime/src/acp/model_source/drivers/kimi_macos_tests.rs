use super::{AcpLaunchProfile, configure};
use agent_config::schema::AcpAgentConfig;
use model_protocols::ModelProtocol;
use model_transport::RelayIdentity;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_macos_kimi_uses_the_selected_native_protocol_in_private_configuration() {
    let relay = "http://127.0.0.1:12345";
    for (url, adapter, protocol, kind, relay_url) in [
        (
            "https://api.kimi.com/coding/v1",
            "anthropic",
            ModelProtocol::Messages,
            "anthropic",
            relay.to_owned(),
        ),
        (
            "https://api.kimi.ai/coding/v1",
            "openai-compatible",
            ModelProtocol::Chat,
            "openai",
            format!("{relay}/v1"),
        ),
        (
            "https://example.invalid/backend-api/codex/responses",
            "openai-responses",
            ModelProtocol::Responses,
            "openai_responses",
            format!("{relay}/v1"),
        ),
    ] {
        let api = ApiInfo {
            id: "fixture-model".into(),
            url: url.into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("kimi", &api).unwrap(), protocol);
        let mut profile = AcpLaunchProfile::new(
            &AcpAgentConfig {
                command: "kimi".into(),
                args: vec!["acp".into()],
                ..Default::default()
            },
            RelayIdentity {
                tenant: Default::default(),
                project: "project".into(),
                session: "kimi-macos".into(),
                provider: "fixture-provider".into(),
                model: api.id.clone(),
                generation: 0,
            },
        )
        .unwrap();
        profile.model_api = Some(api);
        configure(&mut profile, relay).unwrap();

        let home = std::path::Path::new(&profile.config().env["KIMI_CODE_HOME"]);
        let config = std::fs::read_to_string(home.join("config.toml")).unwrap();
        let settings: toml::Table = config.parse().unwrap();
        let provider = &settings["providers"]["session-provider"];
        assert_eq!(provider["type"].as_str(), Some(kind));
        assert_eq!(provider["base_url"].as_str(), Some(relay_url.as_str()));
        assert_eq!(provider["api_key_env"].as_str(), Some("VW_KIMI_RELAY_TOKEN"));
        assert!(provider.get("api_key").is_none());
        assert!(!config.contains(url));
        assert!(!config.contains(profile.binding.bearer_token()));
        assert!(profile.config().env["VW_KIMI_RELAY_TOKEN"] == profile.binding.bearer_token());
    }
}

#[test]
fn acp_macos_kimi_gates_bound_launch_by_architecture_and_native_artifact() {
    use std::os::unix::fs::PermissionsExt;

    let arm64 = cfg!(target_arch = "aarch64");
    let session_model = if arm64 {
        Capability::Supported { source: Source::SessionModel }
    } else {
        Capability::Unsupported { source: Source::SessionModel, reason: Reason::UnsupportedCli }
    };
    assert_eq!(
        super::super::capabilities("kimi"),
        vec![session_model, Capability::Supported { source: Source::CliLocal }]
    );

    let root = tempfile::tempdir().unwrap();
    let executable = root.path().join("kimi");
    std::fs::write(&executable, b"synthetic executable with the expected name").unwrap();
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).unwrap();
    let verify = |command| acp_agent_registry::verify_bound_model_executable("kimi", command);
    let error = verify(executable.to_str().unwrap()).unwrap_err();
    if arm64 {
        assert!(error.contains("reviewed native 2.5.0"));
        assert!(verify("kimi").unwrap_err().contains("absolute"));
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(verify(executable.to_str().unwrap()).unwrap_err().contains("Invalid"));
    } else {
        assert!(error.contains("Darwin arm64"));
    }
}

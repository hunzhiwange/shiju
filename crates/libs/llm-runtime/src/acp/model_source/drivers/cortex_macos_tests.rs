use super::{AcpLaunchProfile, configure};

#[test]
fn acp_macos_cortex_code_uses_chat_for_the_client_protocol() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        url: "http://127.0.0.1:12345/v1".into(),
        adapter: "openai-responses".into(),
        protocols: None,
    };

    assert_eq!(
        super::super::source_protocol("cortex-code", &api).unwrap(),
        model_protocols::ModelProtocol::Chat
    );
}

#[test]
fn acp_macos_cortex_code_rejects_unreviewed_executable_before_writing_relay_config() {
    let workspace = tempfile::tempdir().unwrap();
    let command = workspace.path().join("cortex");
    std::fs::write(&command, b"unreviewed fixture").unwrap();
    let config = agent_config::schema::AcpAgentConfig {
        command: command.to_str().unwrap().into(),
        args: vec!["acp".into(), "serve".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:cortex-code".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    let mut profile = AcpLaunchProfile::new(&config, identity).unwrap();
    let initial_env = profile.config().env.clone();
    let error =
        configure(&mut profile, "http://127.0.0.1:12345/", workspace.path().to_str().unwrap())
            .unwrap_err();

    assert!(error.to_string().contains("not the reviewed patched release"));
    assert_eq!(profile.config().env, initial_env);
    assert!(profile.session_model_id.is_none());
    assert!(!profile.directory().join("cortex-launch.json").exists());
}

#[cfg(target_arch = "x86_64")]
#[test]
fn acp_macos_cortex_code_intel_keeps_only_cli_local() {
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    assert_eq!(
        super::super::capabilities("cortex-code"),
        [
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ],
    );
}

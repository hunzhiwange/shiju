use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_hermes_keeps_chat_as_client_protocol() {
    for (adapter, url) in [
        ("openai-compatible", "https://example.invalid/v1"),
        ("openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api = ApiInfo {
            id: "fixture-hermes-model".into(),
            url: url.into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("hermes", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn windows_hermes_requires_reviewed_runtime_for_each_model_source() {
    assert_eq!(acp_agent_registry::reviewed_agent_command("hermes").unwrap(), None);
    let capabilities = super::super::capabilities("hermes");
    let args = ["acp".into()];
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(
            capabilities
                .contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch(
                "hermes",
                "hermes.exe",
                &args,
                session_model
            )
            .unwrap_err(),
            "当前 Windows 架构暂无受审 ACP 托管制品"
        );
    }
}

#[test]
fn windows_hermes_rejects_unreviewed_skill_mount() {
    assert!(crate::acp::skill_mounts::validate("hermes", false).is_ok());
    assert!(crate::acp::skill_mounts::validate("hermes", true).is_err());
}

#[test]
fn windows_hermes_rejects_bound_launch_before_publishing_relay_credentials() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "hermes.exe".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "hermes-windows-fixture".into(),
        session: "session".into(),
        provider: "fixture".into(),
        model: "fixture/model".into(),
        generation: 0,
    };
    // Exercise the driver directly with the existing DACL-verified allocator;
    // normal Hermes profile construction is independently gated.
    assert_eq!(
        super::AcpLaunchProfile::new_for_agent("hermes", &config, identity.clone())
            .err()
            .expect("Hermes private state is not verified")
            .to_string(),
        "private ACP launch directory ACL verification unavailable for this adapter"
    );
    let mut profile =
        super::AcpLaunchProfile::new_for_agent("glm-acp-agent", &config, identity).unwrap();
    profile.model_supports_temperature = true;
    profile.model_api = Some(ApiInfo {
        id: "fixture".into(),
        adapter: "openai-compatible".into(),
        url: "https://example.invalid/v1".into(),
        protocols: None,
    });
    let original_env = profile.config().env.clone();
    let directory = profile.directory().to_path_buf();
    let original_files = std::fs::read_dir(&directory).unwrap().count();
    for endpoint in ["http://127.0.0.1:12345/", "https://example.invalid/"] {
        assert_eq!(
            super::configure(&mut profile, endpoint).unwrap_err().to_string(),
            "Hermes session_model requires a reviewed Windows runtime and private state isolation"
        );
        assert_eq!(profile.config().env, original_env);
        assert_eq!(profile.config().command, config.command);
        assert_eq!(profile.config().args, config.args);
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), original_files);
        assert!(!directory.join("config.yaml").exists());
        assert!(!directory.join(".env").exists());
        assert!(profile.session_model_id.is_none());
    }
    drop(profile);
    assert!(!directory.exists());
}

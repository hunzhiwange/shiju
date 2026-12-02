use super::*;

#[test]
fn harn_selected_model_uses_chat_protocol() {
    let api = serde_json::from_value(serde_json::json!({
        "id": "fixture", "adapter": "openai", "url": "https://example.invalid/v1/chat/completions"
    }))
    .unwrap();
    assert_eq!(source_protocol("harn", &api).unwrap(), model_protocols::ModelProtocol::Chat);
    assert_eq!(verified_release("harn"), Some("0.10.201"));
}

#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
#[test]
fn acp_macos_harn_intel_keeps_both_model_sources_gated() {
    use crate::acp::source_selection::validate_source_capability;
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    let capabilities = capabilities("harn");
    for source in [Source::SessionModel, Source::CliLocal] {
        assert!(capabilities.contains(&Capability::Unsupported {
            source,
            reason: Reason::UnsupportedCli,
        }));
        assert_eq!(
            validate_source_capability(&capabilities, source),
            Err(Reason::UnsupportedCli)
        );
    }
}

fn profile() -> AcpLaunchProfile {
    // GLM is currently the only adapter allowed to allocate a Windows launch directory.
    let private_directory_fixture = if cfg!(windows) { "glm-acp-agent" } else { "" };
    AcpLaunchProfile::new_for_agent(
        private_directory_fixture,
        &agent_config::schema::AcpAgentConfig { command: "harn".into(), ..Default::default() },
        model_transport::RelayIdentity {
            tenant: Default::default(),
            project: "project".into(),
            session: "session:harn".into(),
            provider: "provider".into(),
            model: "selected-model".into(),
            generation: 0,
        },
    )
    .unwrap()
}

#[cfg(not(windows))]
#[test]
fn harn_rejects_unreviewed_arguments_and_environment() {
    for config in [
        agent_config::schema::AcpAgentConfig {
            command: "harn".into(),
            args: vec!["other.harn".into()],
            ..Default::default()
        },
        agent_config::schema::AcpAgentConfig {
            command: "harn".into(),
            env: std::collections::HashMap::from([("HARN_LLM_PROVIDER".into(), "other".into())]),
            ..Default::default()
        },
    ] {
        let identity = profile().binding.identity().clone();
        let mut p = AcpLaunchProfile::new(&config, identity).unwrap();
        assert!(harn::configure(&mut p, "http://127.0.0.1:12345", "/workspace").is_err());
        assert!(!p.config().env.contains_key("SHIJU_HARN_RELAY_TOKEN"));
    }
}

#[cfg(windows)]
#[test]
fn windows_harn_rejects_managed_launch_before_writing_private_state() {
    let mut profile = profile();
    let workspace = tempfile::tempdir().unwrap();
    let error = harn::configure(
        &mut profile,
        "http://127.0.0.1:12345",
        workspace.path().to_str().unwrap(),
    )
    .unwrap_err();
    assert_eq!(error.to_string(), "Harn has no reviewed Windows managed launch");
    for name in ["providers.toml", "agent.harn", "state"] {
        assert!(!profile.directory().join(name).exists());
    }
    assert!(!profile.config().env.contains_key("SHIJU_HARN_RELAY_TOKEN"));
}

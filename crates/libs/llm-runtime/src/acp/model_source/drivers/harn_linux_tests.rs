use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

#[test]
fn acp_linux_harn_keeps_both_model_sources_gated() {
    let capabilities = super::super::capabilities("harn");
    for source in [AcpModelSource::SessionModel, AcpModelSource::CliLocal] {
        assert!(capabilities.contains(&AcpModelSourceCapability::Unsupported {
            source,
            reason: AcpModelSourceRejectionReason::UnsupportedCli,
        }));
    }
}

#[test]
fn acp_linux_harn_source_protocol_stays_chat_for_responses_upstream() {
    let api = serde_json::from_value(serde_json::json!({
        "id": "fixture",
        "adapter": "openai",
        "url": "https://example.invalid/v1/responses"
    }))
    .unwrap();
    assert_eq!(
        super::super::source_protocol("harn", &api).unwrap(),
        model_protocols::ModelProtocol::Chat
    );
}

#[test]
fn acp_linux_harn_rejects_unreviewed_managed_launch() {
    let error =
        model_source::verify_session_model_launch("harn", "/private/harn", &[]).unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
}

#[test]
fn acp_linux_harn_rejects_unreviewed_skill_and_mcp_selection() {
    assert!(skill_mounts::validate("harn", true).is_err());
    assert!(skill_mounts::validate("harn", false).is_ok());
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(request::validate_linux_session_mcp("harn", source, true).is_err());
        assert!(request::validate_linux_session_mcp("harn", source, false).is_ok());
    }
}

#[test]
fn acp_linux_harn_direct_driver_rejects_before_creating_private_relay_files() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "/private/harn".into(),
        ..Default::default()
    };
    let mut profile = super::AcpLaunchProfile::new(
        &config,
        model_transport::RelayIdentity {
            tenant: Default::default(),
            project: "project".into(),
            session: "session:harn".into(),
            provider: "provider".into(),
            model: "selected-model".into(),
            generation: 0,
        },
    )
    .unwrap();
    let error = super::configure(&mut profile, "http://127.0.0.1:12345", "/workspace").unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
    for name in ["providers.toml", "agent.harn", "state"] {
        assert!(!profile.directory().join(name).exists());
    }
    assert!(!profile.config().env.contains_key("SHIJU_HARN_RELAY_TOKEN"));
}

#[test]
fn acp_linux_harn_pending_review_does_not_register_a_model_driver() {
    assert!(super::linux_driver().is_none());
    assert!(acp_agent_registry::reviewed_agent_command("harn").unwrap().is_none());
}

#[test]
fn acp_linux_harn_rejects_responses_before_protocol_conversion() {
    let mut profile = super::AcpLaunchProfile::new(
        &Default::default(),
        model_transport::RelayIdentity {
            tenant: Default::default(),
            project: "project".into(),
            session: "session:harn".into(),
            provider: "provider".into(),
            model: "model".into(),
            generation: 0,
        },
    )
    .unwrap();
    profile.model_api = Some(
        serde_json::from_value(serde_json::json!({
            "id":"fixture","adapter":"openai","url":"https://example.invalid/v1/responses"
        }))
        .unwrap(),
    );
    let error = super::super::launch_route("harn", &profile).unwrap_err();
    assert!(
        error.to_string().contains("Harn Linux read-only binding requires a native Chat upstream")
    );
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_harn_projects_the_bound_output_limit_into_provider_defaults() {
    let provider = "fixture";
    let model = "fixture/vendor/model";
    for (output, expected) in [(0, None), (1024, Some(1024)), (32_768, Some(16_384))] {
        let config = super::linux::providers_config(provider, model, output).unwrap();
        let config = toml::from_str::<toml::Value>(&config).unwrap();
        assert_eq!(config["default_provider"].as_str(), Some(provider));
        assert_eq!(
            config["providers"][provider]["base_url"].as_str(),
            Some("http://127.0.0.1:1/v1")
        );
        assert_eq!(
            config.get("model_defaults")
                .and_then(|defaults| defaults.get(model))
                .and_then(|route| route.get("max_tokens"))
                .and_then(toml::Value::as_integer),
            expected
        );
    }
}

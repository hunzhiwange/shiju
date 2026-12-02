use super::*;

#[test]
fn dimcode_selected_model_uses_chat_protocol() {
    let api = serde_json::from_value(serde_json::json!({
        "id": "fixture", "adapter": "openai", "url": "https://example.invalid/v1/chat/completions"
    }))
    .unwrap();
    assert_eq!(source_protocol("dimcode", &api).unwrap(), model_protocols::ModelProtocol::Chat);
    assert_eq!(verified_release("dimcode"), Some("0.5.28"));
}

#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
#[test]
fn dimcode_macos_intel_limits_model_sources_to_cli_local() {
    use crate::acp::source_selection::validate_source_capability;
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceRejectionReason as Reason,
    };

    let advertised = capabilities("dimcode");
    assert_eq!(
        validate_source_capability(&advertised, Source::SessionModel),
        Err(Reason::UnsupportedCli)
    );
    assert_eq!(validate_source_capability(&advertised, Source::CliLocal), Ok(()));
}

#[cfg(unix)]
fn profile() -> AcpLaunchProfile {
    let mut profile = AcpLaunchProfile::new(
        &agent_config::schema::AcpAgentConfig {
            command: "dim".into(),
            args: vec!["acp".into()],
            ..Default::default()
        },
        model_transport::RelayIdentity {
            tenant: Default::default(),
            project: "project".into(),
            session: "session:dimcode".into(),
            provider: "provider".into(),
            model: "selected-model".into(),
            generation: 0,
        },
    )
    .unwrap();
    profile.model_supports_tool_call = true;
    profile
}

#[test]
#[cfg(unix)]
fn dimcode_private_model_configuration_is_revoked() {
    let mut p = profile();
    dimcode::configure(&mut p, "http://127.0.0.1:12345", "/workspace").unwrap();
    assert_eq!(p.config().args, ["acp"]);
    assert_eq!(p.session_model_id.as_deref(), Some("session-selected/selected-model"));
    let home = std::path::Path::new(&p.config().env["DIMCODE_HOME"]);
    let config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(home.join("providers.json")).unwrap()).unwrap();
    assert_eq!(config["providers"][0]["apiKey"], p.binding.bearer_token());
    assert_eq!(config["providers"][0]["baseUrl"], "http://127.0.0.1:12345/v1");
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(home).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(
        std::fs::metadata(home.join("providers.json")).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let binding = p.binding.clone();
    let token = binding.bearer_token().to_owned();
    let path = p.directory().to_owned();
    drop(p);
    assert!(!path.exists());
    assert!(!binding.accepts(&token, binding.identity()));
}

#[test]
#[cfg(unix)]
fn dimcode_rejects_overrides_and_nonlocal_relays() {
    for endpoint in
        ["https://example.com", "http://127.0.0.1:12345/v1", "http://user@127.0.0.1:12345"]
    {
        let mut p = profile();
        assert!(dimcode::configure(&mut p, endpoint, "/workspace").is_err());
        assert!(!p.config().env.contains_key("OPENAI_API_KEY"));
    }
    for key in ["OPENAI_API_BASE", "NODE_OPTIONS", "LANGSMITH_TRACING"] {
        let p = profile();
        let mut config = p.config().clone();
        config.env.remove(super::super::profile::REFERENCE_ENV);
        config.env.insert(key.into(), "override".into());
        let mut p = AcpLaunchProfile::new(&config, p.binding.identity().clone()).unwrap();
        p.model_supports_tool_call = true;
        assert!(dimcode::configure(&mut p, "http://127.0.0.1:12345", "/workspace").is_err());
    }
    let p = profile();
    let mut config = p.config().clone();
    config.env.remove(super::super::profile::REFERENCE_ENV);
    config.args = vec!["--model".into(), "other".into()];
    let mut p = AcpLaunchProfile::new(&config, p.binding.identity().clone()).unwrap();
    assert!(dimcode::configure(&mut p, "http://127.0.0.1:12345", "/workspace").is_err());
}

#[test]
#[cfg(unix)]
fn dimcode_rejects_project_provider_override() {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::create_dir(workspace.path().join(".dimcode")).unwrap();
    std::fs::write(workspace.path().join(".dimcode/providers.json"), "{}").unwrap();
    assert!(
        dimcode::configure(
            &mut profile(),
            "http://127.0.0.1:12345",
            workspace.path().to_str().unwrap()
        )
        .is_err()
    );
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn acp_linux_dimcode_keeps_bound_model_gated() {
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    assert_eq!(
        capabilities("dimcode"),
        vec![
            Capability::Unsupported { source: Source::SessionModel, reason: Reason::UnsupportedCli },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
    let error = super::super::verify_session_model_launch("dimcode", "dim", &["acp".into()])
        .unwrap_err();
    assert_eq!(error.to_string(), "dimcode: no verified Linux session_model launch");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn acp_linux_dimcode_uses_chat_even_for_responses_upstream() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        url: "https://example.invalid/v1/responses".into(),
        adapter: "openai-responses".into(),
        protocols: None,
    };
    assert_eq!(source_protocol("dimcode", &api).unwrap(), model_protocols::ModelProtocol::Chat);
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn acp_platform_dimcode_contract_rejects_unmanaged_project_mcp() {
    let workspace = tempfile::tempdir().unwrap();
    let project_mcp = workspace.path().join(".mcp.json");
    std::fs::write(
        &project_mcp,
        br#"{"mcpServers":{"native":{"type":"http","url":"http://127.0.0.1:1/mcp"}}}"#,
    )
    .unwrap();
    let mut launch = profile();
    let error = dimcode::configure(
        &mut launch,
        "http://127.0.0.1:12345",
        workspace.path().to_str().unwrap(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("DimCode project MCP"));
    assert!(!launch.directory().join("v2").exists());
    assert!(!launch.config().env.contains_key("DIMCODE_HOME"));
}

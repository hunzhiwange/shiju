use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_auggie_managed_model_requires_the_complete_reviewed_installation() {
    let capabilities = super::super::capabilities("auggie");
    assert!(capabilities.contains(&Capability::Supported { source: Source::CliLocal }));
    let reviewed = acp_agent_registry::reviewed_agent_command("auggie").unwrap();
    let expected = if reviewed.is_some() {
        Capability::Supported { source: Source::SessionModel }
    } else {
        Capability::Unsupported { source: Source::SessionModel, reason: Reason::UnsupportedCli }
    };
    assert!(capabilities.contains(&expected));
    // A same-name PATH command never substitutes for either installed/derived entry.
    let error = model_source::verify_session_model_launch("auggie", "auggie", &["--acp".into()])
        .unwrap_err();
    assert!(error.to_string().contains("reviewed") || error.to_string().contains("installed"));
}

#[test]
fn acp_linux_auggie_client_protocol_stays_chat_for_responses_upstream() {
    let api = serde_json::from_value(serde_json::json!({
        "id": "fixture",
        "adapter": "openai",
        "url": "https://example.invalid/v1/responses"
    }))
    .unwrap();
    assert_eq!(
        super::super::source_protocol("auggie", &api).unwrap(),
        model_protocols::ModelProtocol::Chat
    );
}

#[test]
fn acp_linux_auggie_selected_resources_require_verified_launch() {
    let installed = acp_agent_registry::reviewed_agent_command("auggie").unwrap().is_some();
    assert!(skill_mounts::validate("auggie", false).is_ok());
    assert_eq!(skill_mounts::validate("auggie", true).is_ok(), installed);
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("auggie", source, false).is_ok());
        assert_eq!(
            request::validate_linux_session_mcp("auggie", source, true).is_ok(),
            installed && source == Source::SessionModel
        );
    }
}

#[test]
fn acp_linux_auggie_private_projection_uses_exact_host_origin_and_bearer() {
    let servers: Vec<agent_client_protocol::McpServer> =
        serde_json::from_value(serde_json::json!([
            {"type":"http", "name":"fixture", "url":"http://127.0.0.1:1/shiju-vtcode-mcp/fixture",
             "headers":[{"name":"Authorization", "value":"Bearer fixture-private"}]}
        ]))
        .unwrap();
    let tools = vec!["read_fixture".to_owned()];
    let projection = super::linux_mcp_projection(&servers, &tools).unwrap();
    assert_eq!(projection["mcpTools"], serde_json::json!(tools));
    assert_eq!(projection["mcpServers"], serde_json::to_value(&servers).unwrap());
    assert!(super::linux_mcp_projection(&servers, &["*:allow".into()]).is_err());
    assert!(
        super::linux_mcp_projection(&servers, &["read_fixture".into(), "read_fixture".into()])
            .is_err()
    );
    assert!(super::linux_mcp_projection(&[], &tools).is_err());
    assert!(
        super::linux_mcp_projection(&[servers[0].clone(), servers[0].clone()], &tools).is_err()
    );
}

#[test]
fn acp_linux_auggie_private_projection_rejects_direct_stdio_and_foreign_http() {
    for server in [
        serde_json::json!({"name":"fixture", "command":"node", "args":[], "env":[]}),
        serde_json::json!({"type":"http", "name":"fixture", "url":"http://127.0.0.1:2/shiju-vtcode-mcp/fixture",
            "headers":[{"name":"Authorization", "value":"Bearer private"}]}),
        serde_json::json!({"type":"http", "name":"fixture", "url":"http://127.0.0.1:1/shiju-vtcode-mcp/fixture",
            "headers":[]}),
        serde_json::json!({"type":"http", "name":"fixture", "url":"http://127.0.0.1:1/shiju-vtcode-mcp/fixture",
            "headers":[{"name":"Authorization", "value":"Bearer private\n"}]}),
    ] {
        let server = serde_json::from_value(server).unwrap();
        assert!(super::linux_mcp_projection(&[server], &["read_fixture".into()]).is_err());
    }
}

#[test]
fn acp_linux_auggie_overrides_fail_before_installation_discovery() {
    use agent_config::schema::AcpAgentConfig;
    use std::collections::HashMap;
    for (key, value) in [
        ("AUGMENT_DISABLE_AUTO_UPDATE", "0"),
        ("NODE_OPTIONS", "--import=/outside.mjs"),
        ("AUGMENT_API_TOKEN", "fixture-unapproved"),
        ("VW_ACP_LAUNCH_REFERENCE", "unowned"),
    ] {
        let config = AcpAgentConfig {
            command: "/not-installed/auggie".into(),
            args: vec!["--acp".into()],
            env: HashMap::from([(key.into(), value.into())]),
        };
        assert!(
            super::managed_entry(&config)
                .unwrap_err()
                .to_string()
                .contains("without user overrides")
        );
    }
    let fixed = AcpAgentConfig {
        command: "/not-installed/auggie".into(),
        args: vec!["--acp".into()],
        env: HashMap::from([("AUGMENT_DISABLE_AUTO_UPDATE".into(), "1".into())]),
    };
    let error = super::managed_entry(&fixed).unwrap_err().to_string();
    assert!(
        !error.contains("without user overrides"),
        "builtin flag passes syntax policy, but not installation verification"
    );
}

#[test]
fn acp_linux_auggie_mcp_config_is_published_once_and_mount_validation_never_rewrites() {
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "auggie-one-write".into(),
        provider: "fixture".into(),
        model: "fixture".into(),
        generation: 0,
    };
    let profile = super::AcpLaunchProfile::new(&Default::default(), identity).unwrap();
    let model =
        super::linux_model_config(&profile, serde_json::json!({"model":"fixture"})).unwrap();
    assert_eq!(model["mcpServers"], serde_json::json!([]));
    assert_eq!(model["mcpTools"], serde_json::json!([]));
    let bytes = serde_json::to_vec(&model).unwrap();
    let path = profile.write_config("model.json", &bytes).unwrap();
    super::validate_linux_mcp(&profile).unwrap();
    super::validate_linux_mcp(&profile).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert!(profile.write_config("model.json", b"overwrite").is_err());
    let mut changed = model;
    changed["mcpTools"] = serde_json::json!(["injected_coexistence"]);
    let changed = serde_json::to_vec(&changed).unwrap();
    std::fs::write(&path, &changed).unwrap();
    assert!(super::validate_linux_mcp(&profile).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), changed);
}

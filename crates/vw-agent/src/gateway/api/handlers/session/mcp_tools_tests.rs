use super::*;

#[tokio::test]
async fn session_catalog_lists_only_connected_tools_from_fixed_mcp_servers() {
    let _env = crate::test_support::global_async_env_lock().lock().await;
    let _config = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "https://example.test/v1",
        None,
    )
    .await;
    let workspace = tempfile::tempdir().unwrap();
    let fixture = workspace.path().join("fixture.py");
    std::fs::write(
        &fixture,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/session/native_defaults_mcp_fixture.py"
        )),
    )
    .unwrap();
    std::fs::write(
        workspace.path().join(".vwacprc.json"),
        serde_json::to_vec(&serde_json::json!({"mcpServers": [
            {"name": "selected", "command": "python3", "args": [fixture]},
            {"name": "unselected", "command": "python3", "args": [fixture]},
            {"name": "offline", "command": workspace.path().join("missing-mcp-server")},
        ]}))
        .unwrap(),
    )
    .unwrap();
    crate::config::update(serde_json::json!({"agents": {
        "main": {"defaults": {"mcp": {"mode": "fixed", "value": ["selected", "offline"]}}},
        "reviewer": {"defaults": {"mcp": {"mode": "fixed", "value": []}}},
    }}))
    .await
    .unwrap();

    let directory = workspace.path().to_string_lossy().into_owned();
    let tenant = crate::session::ui_store::current_tenant_scope();
    let catalogs =
        super::super::shared::with_tenant_instance(tenant.clone(), directory.clone(), move || {
            Box::pin(async move {
                let mut catalogs = Vec::new();
                for agent in ["main", "reviewer"] {
                    let tools = discover(
                        tenant.clone(),
                        directory.clone(),
                        SessionMcpToolsQuery {
                            directory: Some(directory.clone()),
                            session_id: None,
                            agent: agent.into(),
                        },
                    )
                    .await
                    .unwrap();
                    catalogs.push(tools);
                }
                Ok(catalogs)
            })
        })
        .await
        .unwrap();
    assert_eq!(catalogs[0].len(), 1);
    assert_eq!(catalogs[0][0].display_name, "selected: Echo Tool");
    assert!(catalogs[1].is_empty());
}

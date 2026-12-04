use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

#[test]
fn sigit_linux_uses_the_isolated_workspace_and_disables_native_callbacks() {
    let workspace = Path::new("/host/private/project");
    let isolated = Path::new(acp_host_io::isolated_stdio::ISOLATED_UNIX_RELAY_WORKSPACE);
    let mut config = crate::types::AcpAgentConfig::default();
    let native = AcpClient::new("sigit", config.clone());
    assert_eq!(native.protocol_workspace(workspace), workspace);
    assert!(!native.sandboxed_native_io());
    config.env.insert("VW_ACP_LAUNCH_REFERENCE".into(), "vw-session-model:abcd".into());
    let readonly = AcpClient::new("sigit", config);
    assert_eq!(readonly.protocol_workspace(workspace), isolated);
    assert!(readonly.sandboxed_native_io());
}

#[test]
fn sigit_linux_relay_rejects_nonlocal_and_extra_routes() {
    assert_eq!(relay("http://127.0.0.1:12345/").unwrap().port(), 12345);
    for endpoint in [
        "https://127.0.0.1:1/",
        "http://localhost:1/",
        "http://127.0.0.1:0/",
        "http://127.0.0.1:1/v1",
        "http://127.0.0.1:1/?token=secret",
        "http://127.0.0.1:1@remote/",
    ] {
        assert!(relay(endpoint).is_err());
    }
}

#[test]
fn sigit_linux_spawn_requires_the_active_lease_for_the_exact_staged_entry() {
    let directory = tempfile::tempdir().unwrap();
    let launch = directory.path().canonicalize().unwrap().join("launch");
    let stage = launch.join("linux");
    let entry = stage.join("package/sigit");
    let mut config = crate::types::AcpAgentConfig {
        command: entry.to_str().unwrap().into(),
        args: vec!["--acp".into()],
        env: std::collections::HashMap::from([
            ("VW_ACP_LAUNCH_REFERENCE".into(), "vw-session-model:abcd".into()),
            ("SHIJU_SIGIT_LINUX_ROOT".into(), stage.to_str().unwrap().into()),
        ]),
    };
    let client =
        |config| AcpClient::new("sigit", config).with_permission_mode(PermissionMode::ApproveReads);
    assert!(matches!(
        client(config.clone()).spawn_child(),
        Err(AcpError::Initialize(reason)) if reason.contains("was not derived by this request host")
    ));
    config.command = stage.join("sigit").to_str().unwrap().into();
    assert!(matches!(
        client(config).spawn_child(),
        Err(AcpError::Initialize(reason)) if reason.contains("overlaps its private stage")
    ));
}

#[test]
fn sigit_linux_mcp_spawn_rejects_persistent_v7_and_unleased_stage() {
    use agent_client_protocol::{HttpHeader, McpServerHttp};
    use std::sync::Arc;

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let server = McpServer::Http(
        McpServerHttp::new("selected", "http://127.0.0.1:1/shiju-vtcode-mcp/selected")
            .headers(vec![HttpHeader::new("Authorization", format!("Bearer {}", "a".repeat(64)))]),
    );
    for runtime in [root.join("sigit-1.7.10-linux-readonly-v7"), root.join("launch/linux")] {
        let entry = runtime.join("package/sigit");
        fs::create_dir_all(entry.parent().unwrap()).unwrap();
        fs::write(&entry, b"unleased fixture").unwrap();
        let config = crate::types::AcpAgentConfig {
            command: entry.to_str().unwrap().into(),
            args: vec!["--acp".into()],
            env: std::collections::HashMap::from([
                ("VW_ACP_LAUNCH_REFERENCE".into(), "vw-session-model:abcd".into()),
                ("SHIJU_SIGIT_LINUX_ROOT".into(), runtime.to_str().unwrap().into()),
                (MCP_SOCKET_ENV.into(), root.join("mcp.sock").to_str().unwrap().into()),
            ]),
        };
        let client = AcpClient::new("sigit", config)
            .with_permission_mode(PermissionMode::ApproveReads)
            .with_mcp_servers(vec![server.clone()])
            .with_permission_confirmation(Arc::new(|_, _| Box::pin(async { false })))
            .with_managed_mcp_approval(Some(Arc::new(|_, _, _, _| false)));
        assert!(matches!(
            client.spawn_child(),
            Err(AcpError::Initialize(reason)) if reason.contains("was not derived by this request host")
        ));
    }
}

#[test]
fn sigit_linux_config_requires_private_fixed_model_data() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("sigit.json");
    fs::write(
        &path,
        serde_json::to_vec(&serde_json::json!({"model":"fixture", "token":"a".repeat(64)}))
            .unwrap(),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(verify_config(root.path(), &[], &[]).is_ok());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(verify_config(root.path(), &[], &[]).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(root.path().join("extra"), b"config").unwrap();
    assert!(verify_config(root.path(), &[], &[]).is_err());
    fs::remove_file(root.path().join("extra")).unwrap();
    fs::rename(&path, root.path().join("target")).unwrap();
    symlink(root.path().join("target"), &path).unwrap();
    assert!(verify_config(root.path(), &[], &[]).is_err());
}

#[test]
fn sigit_linux_config_requires_exact_skill_snapshot_directories() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("sigit.json");
    fs::write(
        &config,
        serde_json::json!({
            "model": "fixture",
            "token": "a".repeat(64),
            "skill_directories": ["/run/shiju/skills/chosen"],
        })
        .to_string(),
    )
    .unwrap();
    fs::set_permissions(&config, Permissions::from_mode(0o600)).unwrap();
    assert!(verify_config(root.path(), &[], &["/run/shiju/skills/chosen".into()]).is_ok());
    assert!(verify_config(root.path(), &[], &["/run/shiju/skills/unselected".into()]).is_err());
    assert!(verify_config(root.path(), &[], &[]).is_err());
}

#[test]
fn sigit_linux_config_binds_the_distinct_mcp_bearer_to_the_fixed_http_projection() {
    use agent_client_protocol::{HttpHeader, McpServerHttp, McpServerStdio};

    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("sigit.json");
    let model = "a".repeat(64);
    let mcp = "b".repeat(64);
    let url = "http://127.0.0.1:1/shiju-vtcode-mcp/selected";
    let selected = |url, token| {
        McpServer::Http(
            McpServerHttp::new("selected", url)
                .headers(vec![HttpHeader::new("Authorization", format!("Bearer {token}"))]),
        )
    };
    let config = |token| {
        fs::write(
            &path,
            serde_json::to_vec(&serde_json::json!({
                "model": "fixture", "token": model, "mcp_token": token
            }))
            .unwrap(),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    };
    config(&mcp);
    assert!(verify_config(root.path(), &[selected(url, &mcp)], &[]).is_ok());
    assert!(verify_config(root.path(), &[], &[]).is_err());
    assert!(verify_config(root.path(), &[selected(url, &model)], &[]).is_err());
    assert!(verify_config(root.path(), &[selected(url, &mcp), selected(url, &mcp)], &[]).is_err());
    assert!(
        verify_config(
            root.path(),
            &[selected("http://127.0.0.1:2/shiju-vtcode-mcp/selected", &mcp)],
            &[]
        )
        .is_err()
    );
    let stdio = McpServer::Stdio(McpServerStdio::new("selected", "/host/bin/service"));
    assert!(verify_config(root.path(), &[stdio], &[]).is_err());
    config(&model);
    assert!(verify_config(root.path(), &[selected(url, &model)], &[]).is_err());
}

#[test]
fn sigit_linux_skill_config_cannot_borrow_a_separate_mcp_review() {
    use agent_client_protocol::{HttpHeader, McpServerHttp};

    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("sigit.json");
    let token = "b".repeat(64);
    let skills = [PathBuf::from("/run/shiju/skills/chosen")];
    let servers = [McpServer::Http(
        McpServerHttp::new("selected", "http://127.0.0.1:1/shiju-vtcode-mcp/selected")
            .headers(vec![HttpHeader::new("Authorization", format!("Bearer {token}"))]),
    )];
    fs::write(
        &path,
        serde_json::json!({
            "model": "fixture", "token": "a".repeat(64),
            "mcp_token": token, "skill_directories": skills,
        }).to_string(),
    )
    .unwrap();
    fs::set_permissions(&path, PermissionsExt::from_mode(0o600)).unwrap();
    assert!(matches!(
        verify_config(root.path(), &servers, &skills),
        Err(AcpError::Initialize(reason)) if reason.contains("separate reviewed launches")
    ));
}

#[test]
fn sigit_linux_stage_lease_rejects_concurrent_launch_and_public_directory() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().canonicalize().unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    let lease = private_stage(&path).unwrap();
    assert!(private_stage(&path).is_err());
    drop(lease);
    assert!(private_stage(&path).is_ok());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(private_stage(&path).is_err());
}

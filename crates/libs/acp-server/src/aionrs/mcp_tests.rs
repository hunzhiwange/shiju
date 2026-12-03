use super::{Approval, Approvals, take_approval};
use serde_json::json;

#[test]
fn aionrs_mcp_approval_only_consumes_the_exact_call_once() {
    let approvals = Approvals::default();
    let args = json!({"symbol": "mountRueSiteApp"});
    approvals
        .lock()
        .unwrap()
        .insert("callers".into(), Approval { arguments: args.clone(), call_id: None });

    assert!(!take_approval(&approvals, "query", &args, None));
    assert!(!take_approval(&approvals, "callers", &json!({"symbol": "other"}), None));
    assert!(take_approval(&approvals, "callers", &args, None));
    assert!(!take_approval(&approvals, "callers", &args, None));
}

#[test]
fn acp_linux_aionrs_mcp_grant_requires_the_matching_call_id() {
    let approvals = Approvals::default();
    let args = json!({"symbol": "mountRueSiteApp"});
    approvals.lock().unwrap().insert(
        "callers".into(),
        Approval { arguments: args.clone(), call_id: Some("approved-call".into()) },
    );

    assert!(!take_approval(&approvals, "callers", &args, None));
    assert!(!take_approval(&approvals, "callers", &args, Some("other-call")));
    assert!(!take_approval(&approvals, "other", &args, Some("approved-call")));
    assert!(!take_approval(
        &approvals,
        "callers",
        &json!({"symbol": "other"}),
        Some("approved-call"),
    ));
    assert!(take_approval(&approvals, "callers", &args, Some("approved-call")));
    assert!(!take_approval(&approvals, "callers", &args, Some("approved-call")));
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[tokio::test]
#[ignore = "requires a real RustCodeGraph binary and indexed RueJS fixture"]
async fn aionrs_mcp_routes_real_graph_results_through_a_read_only_mount() {
    use super::{Catalog, Mount};
    use agent_client_protocol::{McpServer, McpServerStdio};
    use std::path::PathBuf;

    let workspace = PathBuf::from(std::env::var_os("SHIJU_AIONRS_MCP_TEST_WORKSPACE").unwrap())
        .canonicalize()
        .unwrap();
    let executable = PathBuf::from(std::env::var_os("SHIJU_AIONRS_MCP_TEST_GRAPH").unwrap());
    let state = tempfile::tempdir().unwrap();
    let root = state.path().canonicalize().unwrap();
    let policy = json!({"shiju.aionrs.toolPolicy":{
        "allow":["rustcodegraph_query","ruejs_graph_probe__rustcodegraph_callers","rustcodegraph_node","rustcodegraph_files"],
        "deny":["ruejs_graph_probe__rustcodegraph_files"]
    }});
    let mut mount = Mount::new(
        McpServer::Stdio(
            McpServerStdio::new("ruejs_graph_probe", executable)
                .args(vec![
                    "serve".into(),
                    "--mcp".into(),
                    "--path".into(),
                    workspace.to_str().unwrap().into(),
                    "--no-watch".into(),
                ])
                .meta(policy.as_object().cloned()),
        ),
        &workspace,
        &root,
    )
    .unwrap();
    let catalog = Catalog::default();
    let approvals = Approvals::default();
    let init = mount.request(json!({
        "jsonrpc":"2.0", "id":1, "method":"initialize", "params":{
            "protocolVersion":"2024-11-05", "capabilities":{}, "clientInfo":{"name":"probe","version":"1"}
        }
    }), &catalog, &approvals).await.unwrap();
    assert!(init.get("result").is_some(), "{init}");
    mount
        .request(
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            &catalog,
            &approvals,
        )
        .await
        .unwrap();
    let list = mount
        .request(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}), &catalog, &approvals)
        .await
        .unwrap();
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 3);
    assert_eq!(catalog.lock().unwrap().len(), 3);
    for (index, (tool, args, output)) in [
        ("query", json!({"search":"createRueSiteApp"}), "createRueSiteApp"),
        (
            "callers",
            json!({"symbol":"createRueSiteApp", "projectPath":workspace}),
            "mountRueSiteApp",
        ),
        ("node", json!({"name":"mountRueSiteApp"}), "target.replaceChildren()"),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("mcp__ruejs_graph_probe__rustcodegraph_{tool}");
        let call = json!({
            "jsonrpc":"2.0","id":index+3,"method":"tools/call","params":{"name":name,"arguments":args}
        });
        let denied = mount.request(call.clone(), &catalog, &approvals).await.unwrap();
        assert_eq!(denied["error"]["code"], -32000);
        approvals.lock().unwrap().insert(name, Approval { arguments: args, call_id: None });
        let result = mount.request(call.clone(), &catalog, &approvals).await.unwrap();
        assert_ne!(result["result"]["isError"], true);
        assert!(
            result["result"]["content"][0]["text"].as_str().unwrap().contains(output),
            "{result}"
        );
        let replay = mount.request(call, &catalog, &approvals).await.unwrap();
        assert_eq!(replay["error"]["code"], -32000);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_aionrs_mcp_defers_graph_indexing_to_the_private_worker() {
    use agent_client_protocol::{McpServer, McpServerStdio};
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let program = root.path().join("rustcodegraph");
    std::fs::write(&program, b"unreviewed graph fixture").unwrap();
    let server = McpServer::Stdio(McpServerStdio::new("graph", program).args(vec![
        "serve".into(),
        "--mcp".into(),
        "--path".into(),
        workspace.to_str().unwrap().into(),
        "--no-watch".into(),
    ]));
    let mount = super::Mount::new(server, &workspace, root.path()).unwrap();
    assert!(mount.peer.is_none());
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(mount.scratch.path().metadata().unwrap().permissions().mode() & 0o7777, 0o700);
    assert!(!mount.scratch.path().join(".rustcodegraph").exists());
}

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[tokio::test]
async fn acp_linux_aionrs_broker_shutdown_closes_an_idle_listener() {
    let root = tempfile::tempdir().unwrap();
    let socket = root.path().join("broker.sock");
    let broker = super::Broker::start(socket.clone(), "request-token".into(), root.path(), vec![])
        .await
        .unwrap();
    assert!(socket.exists());
    tokio::time::timeout(std::time::Duration::from_secs(1), broker.shutdown()).await.unwrap();
    assert!(!socket.exists());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn acp_linux_aionrs_model_only_broker_refuses_unreviewed_external_workers() {
    let root = tempfile::tempdir().unwrap();
    let server = agent_client_protocol::McpServer::Stdio(
        agent_client_protocol::McpServerStdio::new("external", "/usr/bin/true"),
    );
    assert!(
        super::Broker::start(
            root.path().join("broker.sock"),
            "a".repeat(64),
            root.path(),
            vec![server],
        )
        .await
        .is_err()
    );
    assert!(!root.path().join("broker.sock").exists());
}

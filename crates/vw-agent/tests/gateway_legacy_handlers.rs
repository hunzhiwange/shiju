#![cfg(not(target_arch = "wasm32"))]

// 覆盖网关处理器保留的兼容重导出接口。

use vw_agent::gateway::api::handlers;

// 兼容重导出通过类型引用固定，避免路由拆分后旧调用方静默失效。
#[test]
fn reexported_legacy_handlers_are_available() {
    let _ = handlers::handle_api_config_get;
    let _ = handlers::handle_api_cron_list;
    let _ = handlers::handle_api_integrations;
    let _ = handlers::handle_api_memory_list;
    let _ = handlers::handle_api_health;
    let _ = handlers::handle_api_tools;
}

#[tokio::test]
async fn model_connection_glm_coding_gateway_rejects_unapproved_plans() {
    use reqwest::{Method, StatusCode, header::HeaderMap};
    use serde_json::json;
    use std::{path::Path, time::Duration};
    use vw_api_transport::id::{COMPANY_ID_HEADER, PLATFORM_ID_HEADER};

    const TEST: &str = "model_connection_glm_coding_gateway_rejects_unapproved_plans";
    const ROOT: &str = "SHIJU_GLM_CODING_TEST_ROOT";
    const KEY: &str = "fixture-glm-key";

    let Some(root) = std::env::var_os(ROOT) else {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let output = tokio::time::timeout(
            Duration::from_secs(45),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", TEST, "--nocapture"])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("VIBEWINDOW_TEST_ROOT", &root)
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env(ROOT, &root)
                .current_dir(&root)
                .kill_on_drop(true)
                .output(),
        )
        .await
        .expect("isolated gateway test timed out")
        .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    };

    let root = Path::new(&root);
    assert_eq!(vw_agent::global::paths().home, root);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let config = vw_agent::Config {
        workspace_dir: root.to_path_buf(),
        config_path: root.join("config.json"),
        ..Default::default()
    };
    let _gateway = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
        vw_agent::gateway::run_gateway("127.0.0.1", address.port(), config).await.unwrap();
    }));
    let base = format!("http://{address}");
    let mut headers = HeaderMap::new();
    headers.insert(PLATFORM_ID_HEADER, "glm-coding-e2e".parse().unwrap());
    headers.insert(COMPANY_ID_HEADER, "fixture-company".parse().unwrap());
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .default_headers(headers)
        .build()
        .unwrap();
    let health = format!("{base}/v1/health");
    tokio::time::timeout(Duration::from_secs(15), async {
        while !client.get(&health).send().await.is_ok_and(|response| response.status().is_success())
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("gateway did not start");

    let methods: Vec<model_types::ProviderConnectionMethod> = client
        .get(format!("{base}/v1/provider/connection-methods"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    for paid in ["zai", "zhipuai"] {
        assert!(
            methods
                .iter()
                .any(|method| method.provider_id == paid && method.method_id == "api-key")
        );
    }
    for plan in ["zai-coding-plan", "zhipuai-coding-plan"] {
        assert!(methods.iter().all(|method| method.provider_id != plan));
        for (method, path, payload) in [
            (
                Method::POST,
                "/v1/provider/connections".to_owned(),
                json!({"provider_id": plan, "method_id": "api-key", "input": {"key": KEY}}),
            ),
            (
                Method::POST,
                "/v1/provider/connections".to_owned(),
                json!({"provider_id": plan, "method_id": "environment-key", "input": {}}),
            ),
            (Method::PUT, format!("/v1/auth/{plan}"), json!({"type": "api", "key": KEY})),
        ] {
            let response = client
                .request(method, format!("{base}{path}"))
                .json(&payload)
                .send()
                .await
                .unwrap();
            let status = response.status();
            let body = response.text().await.unwrap();
            assert_eq!(status, StatusCode::NOT_IMPLEMENTED, "{plan} {path}");
            assert!(body.contains("GLM Coding Plan requires vendor approval for ShiJu"));
            assert!(!body.contains(KEY));
        }
    }
}

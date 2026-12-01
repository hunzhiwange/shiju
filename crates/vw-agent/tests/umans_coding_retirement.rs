#![cfg(not(target_arch = "wasm32"))]

use std::{path::Path, time::Duration};

use agent_database::GlobalDatabase;
use gateway_provider::{ConnectionOwner, ConnectionStore};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use vw_agent::{gateway, provider::provider};
use vw_api_transport::{
    COMPANY_ID_HEADER, DEFAULT_COMPANY_ID, DEFAULT_PLATFORM_ID, LOCAL_HOST_ID, PLATFORM_ID_HEADER,
    TenantScope,
};

const TEST: &str = "model_connection_umans_coding_production_gateway";
const ROOT: &str = "SHIJU_UMANS_RETIREMENT_TEST_ROOT";
const PLAN: &str = "umans-ai-coding-plan";
const WALLET: &str = "umans-ai";
const PLAN_KEY: &str = "fixture-umans-plan-key";
const WALLET_KEY: &str = "fixture-umans-wallet-key";

#[tokio::test]
async fn model_connection_umans_coding_production_gateway() {
    let Some(root) = std::env::var_os(ROOT) else {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let mut child = tokio::process::Command::new(std::env::current_exe().unwrap());
        child
            .args(["--exact", TEST, "--nocapture"])
            .env_clear()
            .env(ROOT, &root)
            .env("HOME", &root)
            .env("VIBEWINDOW_TEST_ROOT", &root)
            .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
            .env("UMANS_AI_CODING_PLAN_API_KEY", PLAN_KEY)
            .env("UMANS_AI_API_KEY", WALLET_KEY)
            .current_dir(&root)
            .kill_on_drop(true);
        #[cfg(windows)]
        if let Some(system_root) = std::env::var_os("SystemRoot") {
            child.env("SystemRoot", system_root);
        }
        let output = tokio::time::timeout(Duration::from_secs(60), child.output())
            .await
            .expect("isolated Umans gateway test timed out")
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed; 0 failed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr),
        );
        return;
    };

    let root = Path::new(&root);
    let project = root.join("project");
    std::fs::create_dir(&project).unwrap();
    let tenant = TenantScope::default();
    let database = GlobalDatabase::for_home(root).unwrap();
    let store =
        ConnectionStore::new(database, &config_runtime_paths::home_config_dir(root)).unwrap();
    let owner = ConnectionOwner {
        tenant: &tenant,
        host: LOCAL_HOST_ID,
        directory: project.to_str().unwrap(),
    };
    let connection = store.save_api_key(&owner, PLAN, "api-key", PLAN_KEY, true).unwrap();
    let connection_path = format!("/provider/connections/{}", connection.connection_id);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let gateway_config = vw_agent::Config {
        workspace_dir: project.clone(),
        config_path: root.join("config.json"),
        ..Default::default()
    };
    let _gateway = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
        gateway::run_gateway("127.0.0.1", port, gateway_config).await.unwrap();
    }));

    let client =
        reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(8)).build().unwrap();
    let request = |method: Method, path: &str| {
        client
            .request(method, format!("http://127.0.0.1:{port}/v1{path}"))
            .header(PLATFORM_ID_HEADER, DEFAULT_PLATFORM_ID)
            .header(COMPANY_ID_HEADER, DEFAULT_COMPANY_ID)
            .header("x-directory", project.to_str().unwrap())
    };
    tokio::time::timeout(Duration::from_secs(15), async {
        while !request(Method::GET, "/health")
            .send()
            .await
            .is_ok_and(|response| response.status().is_success())
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("Umans fixture gateway did not start");

    let methods: Vec<Value> = request(Method::GET, "/provider/connection-methods")
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(methods.iter().all(|method| method["provider_id"] != PLAN));
    for method_id in ["api-key", "environment-key"] {
        assert!(
            methods.iter().any(|method| {
                method["provider_id"] == WALLET && method["method_id"] == method_id
            })
        );
    }

    for (method, path, body) in [
        (
            Method::POST,
            "/provider/connections",
            json!({
                "provider_id": PLAN, "method_id": "api-key", "input": {"key": PLAN_KEY}
            }),
        ),
        (
            Method::POST,
            "/provider/connections",
            json!({
                "provider_id": PLAN, "method_id": "environment-key", "input": {}
            }),
        ),
        (Method::PUT, "/auth/umans-ai-coding-plan", json!({"type": "api", "key": PLAN_KEY})),
        (Method::POST, &format!("{connection_path}/select"), Value::Null),
    ] {
        let response = request(method, path).json(&body).send().await.unwrap();
        let status = response.status();
        let body = response.text().await.unwrap();
        assert_eq!(status, StatusCode::NOT_IMPLEMENTED, "{path}: {body}");
        assert!(body.contains("Umans AI Coding Plan subscriptions ended on August 1, 2026"));
        assert!(!body.contains(PLAN_KEY));
    }

    let connection_id = connection.connection_id.clone();
    agent_project::instance::provide(project.clone(), None, move || {
        Box::pin(async move {
            assert!(provider::get_model(PLAN, "umans-coder").await.is_err());
            assert!(
                provider::get_model_for_connection(PLAN, "umans-coder", &connection_id)
                    .await
                    .is_err()
            );
        })
    })
    .await
    .unwrap();
    let saved: Vec<Value> = request(Method::GET, "/provider/connections")
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(saved.iter().any(|connection| {
        connection["provider_id"] == PLAN && connection["inference_available"] == false
    }));
    request(Method::DELETE, &connection_path).send().await.unwrap().error_for_status().unwrap();
    assert!(store.connection(&owner, &connection.connection_id).is_err());
}

#![cfg(unix)]

use agent_app_services::auth_accounts::{AuthAccountScope, AuthAccountStore};
use agent_database::GlobalDatabase;
use model_types::{ProviderConnectResult, ProviderConnectionFlow, ProviderConnectionSummary};
use reqwest::Method;
use reqwest::{StatusCode, header::HeaderMap};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_util::task::AbortOnDropHandle;
use vw_agent_apps::auth::credential_file::{
    AccountCredential, CredentialFileStore, KimiCredential,
};
use vw_api_app_auth::{AuthRegion, AuthService};
use vw_api_transport::{
    LOCAL_HOST_ID, TenantScope, TimestampMs,
    id::{COMPANY_ID_HEADER, PLATFORM_ID_HEADER},
};

const TEST: &str = "model_connection_kimi_native_gateway_isolates_identity_and_sessions";
const TEST_ROOT: &str = "SHIJU_KIMI_NATIVE_TEST_ROOT";

#[tokio::test]
async fn model_connection_kimi_native_gateway_isolates_identity_and_sessions() {
    let Some(root) = std::env::var_os(TEST_ROOT) else {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let bin = root.join("fixture-bin");
        std::fs::create_dir(&bin).unwrap();
        let program = bin.join("kimi");
        std::fs::write(&program, include_str!("fixtures/kimi_native_runtime.py")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let host_path = std::env::var_os("PATH").unwrap_or_default();
        let path =
            std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&host_path)))
                .unwrap();
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", TEST, "--nocapture"])
                .env_clear()
                .env("PATH", path)
                .env("HOME", &root)
                .env("TMPDIR", &root)
                .env("VIBEWINDOW_TEST_ROOT", &root)
                .env("VIBEWINDOW_CONFIG_DIR", root.join("config"))
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env(TEST_ROOT, &root)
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
            "{stdout}\n{}\n{}",
            String::from_utf8_lossy(&output.stderr),
            std::fs::read_to_string(root.join("fixture-bin/acp-error")).unwrap_or_default()
        );
        return;
    };
    let root = std::path::PathBuf::from(root);
    assert_eq!(vw_agent::global::paths().home, root);

    const METHOD_ID: &str = "kimi-native-device";
    const PROVIDER: &str = "kimi-for-coding";
    const ACCOUNT: &str = "kimi-fixture-account";
    const SECRET: &str = "kimi-fixture-access";
    let tenant = TenantScope::new("kimi-native-e2e", "fixture-company").unwrap();
    let storage_tenant = tenant.clone();
    let (accounts, host, principal) = tokio::task::spawn_blocking(move || {
        use agent_app_services::auth_accounts::AuthAccountMetadata;
        let authorization = gateway_agent_apps::access::authorize_auth_account_read(
            None,
            &Default::default(),
            &storage_tenant,
            LOCAL_HOST_ID,
            AuthService::KimiOauth,
            false,
        )
        .unwrap();
        let root = authorization.host.credential_root.unwrap();
        let database = GlobalDatabase::for_home(&agent_paths::paths().home).unwrap();
        let accounts = AuthAccountStore::new(database, &root).unwrap();
        let scope = AuthAccountScope {
            tenant: &storage_tenant,
            host: &authorization.host.id,
            principal: &authorization.principal,
            service: AuthService::KimiOauth,
        };
        let mut metadata = AuthAccountMetadata::new("global:fixture-user", TimestampMs(1)).unwrap();
        metadata.region = Some(AuthRegion::Global);
        accounts.insert_metadata(&scope, ACCOUNT, &metadata).unwrap();
        CredentialFileStore::new(&root)
            .unwrap()
            .lease_kimi(scope, ACCOUNT, true)
            .unwrap()
            .save(&AccountCredential::KimiOauth(KimiCredential {
                access_token: SECRET.into(),
                refresh_token: "kimi-fixture-refresh".into(),
                expires_at: TimestampMs(4_102_444_800_000),
                region: AuthRegion::Global,
                device_id: "d8c8a37b-175c-4e59-9501-07351b0da278".into(),
            }))
            .unwrap();
        (accounts, authorization.host.id, authorization.principal)
    })
    .await
    .unwrap();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let workspace = root.join("project");
    std::fs::create_dir(&workspace).unwrap();
    let config = vw_agent::Config {
        workspace_dir: workspace.clone(),
        config_path: root.join("config.json"),
        ..Default::default()
    };
    let _gateway = AbortOnDropHandle::new(tokio::spawn(async move {
        vw_agent::gateway::run_gateway("127.0.0.1", address.port(), config).await.unwrap();
    }));
    let mut headers = HeaderMap::new();
    headers.insert(PLATFORM_ID_HEADER, tenant.platform_id().as_ref().parse().unwrap());
    headers.insert(COMPANY_ID_HEADER, tenant.company_id().as_ref().parse().unwrap());
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(15))
        .default_headers(headers)
        .build()
        .unwrap();
    let health = format!("http://{address}/v1/health");
    tokio::time::timeout(Duration::from_secs(20), async {
        while !client.get(&health).send().await.is_ok_and(|reply| reply.status().is_success()) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("gateway did not start");
    let methods = client
        .get(format!("http://{address}/v1/provider/connection-methods"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Vec<model_types::ProviderConnectionMethod>>()
        .await
        .unwrap();
    assert!(methods.iter().any(|method| method.method_id == METHOD_ID
        && method.provider_id == PROVIDER
        && method.kind == model_types::ProviderConnectionKind::DeviceCode
        && method.capabilities.iter().any(|capability| capability == "native-account")));
    for plan in ["kimi-code-plan-cn", "kimi-code-plan-global"] {
        assert!(methods.iter().any(|method| method.provider_id == plan
            && method.method_id == "kimi-code-key"
            && method.kind == model_types::ProviderConnectionKind::ApiKey));
    }
    let directory = workspace.to_string_lossy().into_owned();
    let request = |method, suffix: &str| {
        client
            .request(method, format!("http://{address}/v1/provider/connections{suffix}"))
            .query(&[("directory", directory.as_str())])
    };
    let connect = |input: Value| {
        request(Method::POST, "")
            .json(&json!({"provider_id": PROVIDER, "method_id": METHOD_ID, "input": input}))
    };
    assert_eq!(
        connect(json!({"region": "global", "account_id": ACCOUNT})).send().await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
    let response = connect(json!({"account_id": ACCOUNT}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!response.contains(SECRET));
    assert!(!response.contains(ACCOUNT));
    let ProviderConnectResult::Connected { connection } = serde_json::from_str(&response).unwrap()
    else {
        panic!("expected a stored Kimi account")
    };
    assert_eq!(connection.inference_available, Some(false));
    assert_eq!(connection.account_provider.as_deref(), Some("kimi"));
    let select = format!("/{}/select", connection.connection_id);
    let unavailable = request(Method::POST, &select).send().await.unwrap();
    assert_eq!(unavailable.status(), StatusCode::NOT_IMPLEMENTED);
    assert!(unavailable.text().await.unwrap().contains("isolated runtime"));
    let list = request(Method::GET, "")
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Vec<ProviderConnectionSummary>>()
        .await
        .unwrap();
    assert!(list.iter().any(|entry| entry == &connection && !entry.selected));

    let runtime_path = format!("/{}/kimi-native", connection.connection_id);
    let call = |action: Value| request(Method::POST, &runtime_path).json(&action).send();
    let native = |action| async {
        call(action).await.unwrap().error_for_status().unwrap().json::<Value>().await.unwrap()
    };
    assert_eq!(native(json!({"action":"status"})).await["state"], "authorization_required");
    std::fs::write(root.join("fixture-bin/subject"), "wrong-user").unwrap();
    let challenge = native(json!({"action":"authorize"})).await;
    assert_eq!(challenge["user_code"], "CODE-123");
    assert_eq!(challenge["verification_url"], "https://auth.kimi.ai/activate");
    assert!(!challenge.to_string().contains("fixture-kap-process-token-only"));
    let denied = call(json!({"action":"poll"})).await.unwrap();
    assert_eq!(denied.status(), StatusCode::CONFLICT);
    assert!(denied.text().await.unwrap().contains("another account"));
    assert_eq!(call(json!({"action":"models"})).await.unwrap().status(), StatusCode::CONFLICT);

    std::fs::write(root.join("fixture-bin/subject"), "fixture-user").unwrap();
    let ProviderConnectResult::Pending {
        flow: ProviderConnectionFlow::Pending { flow_id, .. },
        challenge: Some(challenge),
    } = connect(json!({"connection_id":connection.connection_id}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap()
    else {
        panic!("expected a second authorization challenge")
    };
    assert_eq!(challenge.user_code.as_deref(), Some("CODE-123"));
    let flow_url = format!("/flows/{METHOD_ID}/{flow_id}");
    let flow = request(Method::GET, &flow_url)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<ProviderConnectionFlow>()
        .await
        .unwrap();
    assert!(
        matches!(flow, ProviderConnectionFlow::Connected { connection } if connection.selected)
    );
    let retried = request(Method::GET, &flow_url)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<ProviderConnectionFlow>()
        .await
        .unwrap();
    assert!(
        matches!(retried, ProviderConnectionFlow::Connected { connection } if connection.selected)
    );
    assert_eq!(native(json!({"action":"status"})).await["state"], "ready");
    let foreign = request(Method::POST, &runtime_path)
        .header(COMPANY_ID_HEADER, "another-company")
        .json(&json!({"action":"models"}))
        .send()
        .await
        .unwrap();
    assert_eq!(foreign.status(), StatusCode::NOT_FOUND);
    let ready = request(Method::POST, &select)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<ProviderConnectionSummary>()
        .await
        .unwrap();
    assert!(ready.selected);
    assert_eq!(ready.inference_available, Some(false));
    assert_eq!(
        native(json!({"action":"models"})).await,
        json!([
            {"id":"fixture-model","label":"Fixture model","context_tokens":32000}
        ])
    );
    assert_eq!(native(json!({"action":"quota"})).await["windows"]["limit5h"]["usedRatio"], 0.25);
    assert_eq!(
        call(json!({"action":"new_session","model":"foreign-model"})).await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    let session = native(json!({"action":"new_session","model":"fixture-model"})).await;
    let session = session["session_id"].as_str().unwrap();
    let response = call(json!({"action":"prompt","session_id":session,"text":"hello"}))
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(response.headers()[reqwest::header::CACHE_CONTROL], "no-store");
    assert_eq!(response.headers()[reqwest::header::CONTENT_TYPE], "text/event-stream");
    let result = response.text().await.unwrap();
    assert!(result.contains("event: text"), "{result}");
    assert!(result.contains("official fixture reply"), "{result}");
    assert!(result.contains("event: done"), "{result}");

    assert_eq!(native(json!({"action":"revoke"})).await["state"], "revoked");
    assert_eq!(call(json!({"action":"quota"})).await.unwrap().status(), StatusCode::CONFLICT);
    assert_eq!(
        call(json!({"action":"prompt","session_id":session,"text":"hello"}))
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(native(json!({"action":"authorize"})).await["state"], "pending");
    assert_eq!(native(json!({"action":"poll"})).await["state"], "ready");

    tokio::task::spawn_blocking(move || {
        accounts
            .logout_accounts(
                &Default::default(),
                AuthAccountScope {
                    tenant: &tenant,
                    host: &host,
                    principal: &principal,
                    service: AuthService::KimiOauth,
                },
                app_auth_core::logout::LogoutSelection::Account(ACCOUNT),
                None,
            )
            .unwrap();
    })
    .await
    .unwrap();
    assert_eq!(request(Method::POST, &select).send().await.unwrap().status(), StatusCode::CONFLICT);
    assert_eq!(call(json!({"action":"models"})).await.unwrap().status(), StatusCode::CONFLICT);
    assert!(
        request(Method::DELETE, &format!("/{}", connection.connection_id))
            .send()
            .await
            .unwrap()
            .status()
            .is_success()
    );
}

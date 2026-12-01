use model_types::ProviderConnectionKind;

#[test]
fn model_connection_kimi_native_advertises_device_login_separately_from_plan_keys() {
    let method = super::Method::resolve("kimi-native-device").expect("native Kimi gateway method");
    assert_eq!(method.kind, ProviderConnectionKind::DeviceCode);
    assert!(method.capabilities.contains(&"native-account"));
    assert!(!method.capabilities.contains(&"inference"));
    assert_eq!(
        super::Method::resolve(super::kimi_code::METHOD_ID).unwrap().kind,
        ProviderConnectionKind::ApiKey
    );
}

use axum::{Extension, http::StatusCode};
use model_types::{ProviderConnectResult, ProviderConnectionSummary};
use reqwest::Method;
use serde_json::{Value, json};
use std::time::Duration;
use tokio_util::task::AbortOnDropHandle;
use vw_agent_apps::auth::credential_file::{
    AccountCredential, CredentialFileStore, KimiCredential,
};
use vw_api_app_auth::AuthRegion;
use vw_api_transport::{TenantScope, TimestampMs};

const TEST: &str = "model_connection_kimi_native_gateway_preserves_account_without_routing";
const CHILD: &str = "SHIJU_KIMI_NATIVE_TEST_CHILD";

#[tokio::test]
async fn model_connection_kimi_native_gateway_preserves_account_without_routing() {
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &format!("{module}::{TEST}"), "--nocapture"])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("HOME", root.path())
                .env("TMPDIR", root.path())
                .env("VIBEWINDOW_TEST_ROOT", root.path())
                .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env(CHILD, "1")
                .current_dir(root.path())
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
    }

    use super::kimi_native::{METHOD_ID, PROVIDER};
    const ACCOUNT: &str = "kimi-fixture-account";
    const SECRET: &str = "kimi-fixture-access";
    let tenant = TenantScope::default();
    let storage_tenant = tenant.clone();
    let (accounts, host, principal) = tokio::task::spawn_blocking(move || {
        use super::{
            AuthAccountScope, AuthAccountStore, AuthService, GlobalDatabase, LOCAL_HOST_ID,
        };
        use agent_app_services::auth_accounts::AuthAccountMetadata;
        let authorization = super::access::authorize_auth_account_read(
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
        let mut metadata =
            AuthAccountMetadata::new("kimi-fixture-identity", TimestampMs(1)).unwrap();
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
    let router = crate::gateway::api::handlers::provider::router().layer(Extension(tenant.clone()));
    let _gateway = AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    }));
    let client =
        reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(15)).build().unwrap();
    let directory = std::env::current_dir().unwrap().to_string_lossy().into_owned();
    let request = |method, suffix: &str| {
        client
            .request(method, format!("http://{address}/provider/connections{suffix}"))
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

    tokio::task::spawn_blocking(move || {
        accounts
            .logout_accounts(
                &Default::default(),
                super::AuthAccountScope {
                    tenant: &tenant,
                    host: &host,
                    principal: &principal,
                    service: super::AuthService::KimiOauth,
                },
                app_auth_core::logout::LogoutSelection::Account(ACCOUNT),
                None,
            )
            .unwrap();
    })
    .await
    .unwrap();
    assert_eq!(request(Method::POST, &select).send().await.unwrap().status(), StatusCode::CONFLICT);
}

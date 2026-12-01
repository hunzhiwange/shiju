use super::*;
use vw_api_transport::TenantScope;

#[test]
fn model_connection_environment_key_excludes_region_and_lists_api_key() {
    let home = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(home.path()).unwrap();
    let store = ConnectionStore::new(database.clone(), home.path()).unwrap();
    let registry = Registry {
        context: ConnectionContext {
            tenant: TenantScope::default(),
            directory: home.path().to_string_lossy().into_owned(),
            headers: Default::default(),
            database: None,
            browser_on_gateway_host: false,
        },
        database,
        store,
        providers: vec!["amazon-bedrock".into(), "openai".into()],
    };
    agent_env::provide_with(
        [
            ("AWS_REGION".into(), "us-east-1".into()),
            ("OPENAI_API_KEY".into(), "fixture-only-gateway-secret".into()),
        ]
        .into(),
        || {
            let methods = registry.methods();
            assert!(!methods.iter().any(|method| {
                method.provider_id == "amazon-bedrock" && method.method_id == "environment-key"
            }));
            assert!(methods.iter().any(|method| {
                method.provider_id == "openai" && method.method_id == "environment-key"
            }));
            assert!(
                !serde_json::to_string(&methods).unwrap().contains("fixture-only-gateway-secret")
            );
        },
    );
}

#[cfg_attr(test, test)]
fn model_connection_environment_key_revalidates_owner_rotation_and_explicit_selection() {
    use environment_key::{METHOD_ID, catalog, relay_key};

    let home = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(home.path()).unwrap();
    let store = ConnectionStore::new(database.clone(), home.path()).unwrap();
    let registry = Registry {
        context: ConnectionContext {
            tenant: TenantScope::default(),
            directory: home.path().to_string_lossy().into_owned(),
            headers: Default::default(),
            database: None,
            browser_on_gateway_host: false,
        },
        database,
        store,
        providers: vec!["openai".into()],
    };
    let owner = registry.owner();
    let provider = "openai";
    let selection =
        || registry.store.catalog_connections(&owner).unwrap().remove(provider).flatten();
    let list = || registry.list(&owner).unwrap();
    agent_env::provide_with(Default::default(), || {
        let manual = registry
            .store
            .save_api_key(&owner, provider, API_KEY_METHOD_ID, "manual-fixture", true)
            .unwrap();
        let managed = registry
            .store
            .save_managed(
                &owner,
                provider,
                MANAGED_ACCOUNT_METHOD_ID,
                "fixture-principal".into(),
                "fixture-account".into(),
            )
            .unwrap();
        let environment =
            registry.store.save_environment(&owner, provider, METHOD_ID, false).unwrap();
        assert!(
            list().iter().all(|connection| connection.connection_id != environment.connection_id)
        );
        assert!(matches!(
            registry.apply(ConnectionAction::Select(environment.connection_id.clone())),
            Err(error) if error.status == StatusCode::NOT_FOUND
        ));

        agent_env::set("OPENAI_API_KEY", "initial-fixture-key");
        assert_eq!(selection().unwrap().summary, manual);
        assert!(list().contains(&environment));
        registry.store.select(&owner, &managed.connection_id).unwrap();
        let selected = selection().unwrap();
        assert_eq!(selected.summary.method_id, MANAGED_ACCOUNT_METHOD_ID);
        assert!(matches!(selected.credential, ConnectionCredential::Managed { .. }));

        registry.apply(ConnectionAction::Select(environment.connection_id.clone())).unwrap();
        let selected = selection().unwrap();
        let (revision, endpoint, _) = catalog(&owner, &selected).unwrap();
        assert_eq!(endpoint.url, "https://api.openai.com/v1");
        let other_tenant = TenantScope::new("environment-fixture", "other").unwrap();
        let other_user = TenantScope::default()
            .with_user_id(vw_api_transport::UserId::new("other-user").unwrap());
        for denied in [
            ConnectionOwner { tenant: &other_tenant, ..owner },
            ConnectionOwner { tenant: &other_user, ..owner },
            ConnectionOwner { host: "remote-fixture", ..owner },
        ] {
            assert!(catalog(&denied, &selected).is_err());
            assert!(relay_key(&denied, &selected, &revision).is_err());
        }

        agent_env::remove("OPENAI_API_KEY");
        assert!(
            list().iter().all(|connection| connection.connection_id != environment.connection_id)
        );
        assert!(catalog(&owner, &selected).is_err());
        assert!(relay_key(&owner, &selected, &revision).is_err());

        agent_env::set("OPENAI_API_KEY", "rotated-fixture-key");
        let (rotated_revision, _, _) = catalog(&owner, &selected).unwrap();
        assert_ne!(revision, rotated_revision);
        assert!(matches!(
            relay_key(&owner, &selected, &revision),
            Err(error) if error.status == StatusCode::CONFLICT
        ));
        assert_eq!(relay_key(&owner, &selected, &rotated_revision).unwrap(), "rotated-fixture-key");
        let status = serde_json::to_string(&list()).unwrap();
        assert!(status.contains(&environment.connection_id));
        assert!(!status.contains("rotated-fixture-key"));
    });
}

#[cfg_attr(test, tokio::test)]
pub async fn model_connection_environment_key_gateway_keeps_host_key_off_custom_endpoint() {
    use axum::{Json, Router, http::HeaderMap, routing::get};
    use serde_json::json;
    use std::time::Duration;

    const CHILD: &str = "SHIJU_ENVIRONMENT_KEY_TEST_CHILD";
    const TEST: &str =
        "model_connection_environment_key_gateway_keeps_host_key_off_custom_endpoint";
    const ENVIRONMENT_KEY: &str = "fixture-environment-host-key";
    const MANUAL_KEY: &str = "fixture-manual-owner-key";
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let output = tokio::time::timeout(
            Duration::from_secs(60),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args([TEST, "--nocapture"])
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

    let (capture, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", upstream.local_addr().unwrap());
    let upstream = tokio::spawn(async move {
        let router = Router::new().route(
            "/v1/models",
            get(move |headers: HeaderMap| {
                let capture = capture.clone();
                async move {
                    capture.send(headers["authorization"].to_str().unwrap().to_owned()).unwrap();
                    Json(json!({"data": [{"id": "fixture-model"}]}))
                }
            }),
        );
        axum::serve(upstream, router).await.unwrap();
    });
    let tenant = TenantScope::default();
    agent_env::set("AWS_REGION", "us-east-1");
    agent_env::set("GOOGLE_APPLICATION_CREDENTIALS", "/fixture/adc.json");
    agent_env::set("OPENAI_API_KEY", ENVIRONMENT_KEY);
    crate::config::update_global_for_tenant(
        &tenant,
        json!({"providers": {
            "openai": {"api": base},
            "region-only-fixture": {"api": base, "env": ["AWS_REGION"]},
            "adc-path-fixture": {"api": base, "env": ["GOOGLE_APPLICATION_CREDENTIALS"]},
            "alias-fixture": {"api": base, "env": ["OPENAI_API_KEY"]}
        }}),
    )
    .await
    .unwrap();

    let gateway = super::end_to_end_tests::Gateway::start(tenant.clone()).await;
    let (client, gateway_url) = gateway.fixture_http();
    let methods = client
        .get(format!("{gateway_url}/provider/connection-methods"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!methods.contains(ENVIRONMENT_KEY));
    let methods: Vec<ProviderConnectionMethod> = serde_json::from_str(&methods).unwrap();
    let provider_ids = methods
        .iter()
        .filter(|method| method.method_id == environment_key::METHOD_ID)
        .map(|method| method.provider_id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(provider_ids, ["openai"]);

    let connect = |method_id: &str, input| {
        client
            .post(format!("{gateway_url}/provider/connections"))
            .json(&json!({"provider_id": "openai", "method_id": method_id, "input": input}))
            .send()
    };
    let registered = connect(environment_key::METHOD_ID, json!({}))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!registered.contains(ENVIRONMENT_KEY));
    let ProviderConnectResult::Connected { connection: environment } =
        serde_json::from_str(&registered).unwrap()
    else {
        panic!("expected environment connection")
    };
    assert!(!environment.selected);

    crate::session::ui_store::with_tenant_scope(tenant.clone(), async {
        crate::provider::provider::list_for_settings().await.unwrap();
    })
    .await;
    assert!(requests.try_recv().is_err());

    let ProviderConnectResult::Connected { connection: manual } =
        connect(API_KEY_METHOD_ID, json!({"key": MANUAL_KEY}))
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap()
    else {
        panic!("expected manual connection")
    };
    client
        .post(format!("{gateway_url}/provider/connections/{}/select", manual.connection_id))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    client.get(format!("{gateway_url}/provider")).send().await.unwrap().error_for_status().unwrap();
    assert_eq!(requests.try_recv().unwrap(), format!("Bearer {MANUAL_KEY}"));
    assert!(requests.try_recv().is_err());

    let other = gateway.for_tenant(TenantScope::new("environment-fixture", "other").unwrap());
    assert_eq!(other.select(&environment.connection_id).await.0, StatusCode::NOT_FOUND);
    let (status, _) = other
        .request(
            axum::http::Method::POST,
            "/provider/connections",
            json!({"provider_id": "openai", "method_id": environment_key::METHOD_ID}),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let list = || async {
        let (status, body) = gateway
            .request(axum::http::Method::GET, "/provider/connections", serde_json::Value::Null)
            .await;
        assert_eq!(status, StatusCode::OK);
        serde_json::from_value::<Vec<ProviderConnectionSummary>>(body).unwrap()
    };
    assert!(list().await.contains(&environment));
    assert_eq!(gateway.select(&environment.connection_id).await.0, StatusCode::OK);

    agent_env::remove("OPENAI_API_KEY");
    let without_key = list().await;
    assert!(without_key.iter().all(|row| row.connection_id != environment.connection_id));
    assert!(
        without_key.iter().any(|row| row.connection_id == manual.connection_id && !row.selected)
    );
    assert_eq!(gateway.select(&environment.connection_id).await.0, StatusCode::NOT_FOUND);

    const REPLACEMENT: &str = "fixture-replacement-environment-key";
    agent_env::set("OPENAI_API_KEY", REPLACEMENT);
    let selected = list().await;
    assert!(
        selected.iter().any(|row| row.connection_id == environment.connection_id && row.selected)
    );
    assert!(selected.iter().any(|row| row.connection_id == manual.connection_id && !row.selected));
    assert!(!serde_json::to_string(&selected).unwrap().contains(REPLACEMENT));
    assert!(requests.try_recv().is_err());

    #[cfg(not(test))]
    model_connection_environment_key_revalidates_owner_rotation_and_explicit_selection();

    upstream.abort();
}

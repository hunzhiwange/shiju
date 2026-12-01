use super::*;
use axum::{Extension, body::Body, http::Request};
use tower::ServiceExt;
use vw_api_transport::TenantScope;

#[tokio::test]
async fn model_connection_supergrok_device_gateway_reports_missing_client_authorization() {
    let home = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(home.path()).unwrap();
    let app = crate::gateway::api::handlers::provider::router::<()>()
        .layer(Extension(TenantScope::default()))
        .layer(Extension(database));
    let response = app
        .oneshot(
            Request::post("/provider/connections")
                .header("content-type", "application/json")
                .header("x-directory", home.path().to_str().unwrap())
                .body(Body::from(
                    r#"{"provider_id":"xai","method_id":"supergrok-device","input":{}}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
    let body = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
    assert!(String::from_utf8_lossy(&body).contains("requires an xAI-authorized ShiJu client"));
}

#[test]
fn model_connection_supergrok_device_keeps_api_key_available() {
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
        providers: vec!["xai".into()],
    };
    let methods = registry.methods();
    assert!(
        methods
            .iter()
            .any(|method| { method.provider_id == "xai" && method.method_id == API_KEY_METHOD_ID })
    );
    assert!(!methods.iter().any(|method| {
        method.provider_id == "xai" && method.kind == ProviderConnectionKind::DeviceCode
    }));

    let bundled = provider_model_cache::bundled_models("supergrok_device_tests");
    let info = crate::provider::provider::from_models_dev_provider(bundled["xai"].clone());
    agent_env::provide_with(
        [("XAI_API_KEY".into(), "fixture-xai-environment-key".into())].into(),
        || {
            assert_eq!(
                model_transport::credential::credential(&info, None).unwrap(),
                "fixture-xai-environment-key"
            );
        },
    );
}

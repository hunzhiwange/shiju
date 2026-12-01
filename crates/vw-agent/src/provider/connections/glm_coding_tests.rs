use super::*;
use axum::{
    Extension,
    body::Body,
    http::{Method, Request},
};
use serde_json::json;
use tower::ServiceExt;
use vw_api_transport::TenantScope;

const PLANS: [&str; 2] = ["zai-coding-plan", "zhipuai-coding-plan"];
const PAID: [&str; 2] = ["zai", "zhipuai"];
const KEY: &str = "fixture-glm-key";

#[tokio::test]
async fn model_connection_glm_coding_catalog_reports_unavailable() {
    use crate::provider::model_catalog::{ConnectionCatalog, read_connections};

    let catalog = read_connections(crate::config::Config::default(), false, false).await.unwrap();
    for provider in PLANS {
        assert!(matches!(catalog.get(provider), Some(ConnectionCatalog::Unavailable)));
    }
}

#[tokio::test]
async fn model_connection_glm_coding_gateway_reports_missing_authorization() {
    let home = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(home.path()).unwrap();
    use crate::gateway::api::handlers::{auth, provider};
    let app = provider::router::<()>()
        .merge(auth::router())
        .layer(Extension(TenantScope::default()))
        .layer(Extension(database));

    for provider in PLANS {
        for (method, path, input) in [
            (
                Method::POST,
                "/provider/connections".to_owned(),
                json!({
                    "provider_id": provider, "method_id": API_KEY_METHOD_ID, "input": {"key": KEY}
                }),
            ),
            (
                Method::POST,
                "/provider/connections".to_owned(),
                json!({
                    "provider_id": provider, "method_id": environment_key::METHOD_ID, "input": {}
                }),
            ),
            (Method::PUT, format!("/auth/{provider}"), json!({"type": "api", "key": KEY})),
        ] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method(method)
                        .uri(path)
                        .header("content-type", "application/json")
                        .header("x-directory", home.path().to_str().unwrap())
                        .body(Body::from(input.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED, "{provider}");
            let bytes = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
            let body = String::from_utf8_lossy(&bytes);
            assert!(body.contains("GLM Coding Plan requires vendor approval for ShiJu"));
            assert!(!body.contains(KEY));
        }
    }
}

#[test]
fn model_connection_glm_coding_keeps_standard_api_key_available() {
    let home = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(home.path()).unwrap();
    let store = ConnectionStore::new(database.clone(), home.path()).unwrap();
    let registry = Registry {
        context: ConnectionContext::default(),
        database,
        store,
        providers: PLANS.into_iter().chain(PAID).map(String::from).collect(),
    };
    let methods = agent_env::provide_with(
        [("ZHIPU_API_KEY".into(), KEY.into()), ("ZAI_API_KEY".into(), KEY.into())].into(),
        || registry.methods(),
    );
    for provider in PAID {
        assert!(methods.iter().any(|method| {
            method.provider_id == provider && method.method_id == API_KEY_METHOD_ID
        }));
    }
    assert!(methods.iter().all(|method| !PLANS.contains(&method.provider_id.as_str())));
}

#[test]
fn model_connection_glm_coding_saved_key_can_be_removed_but_cannot_be_selected() {
    let home = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(home.path()).unwrap();
    let store = ConnectionStore::new(database.clone(), home.path()).unwrap();
    let registry =
        Registry { context: ConnectionContext::default(), database, store, providers: Vec::new() };
    for provider in PLANS {
        let connection = registry
            .store
            .save_api_key(&registry.owner(), provider, API_KEY_METHOD_ID, KEY, false)
            .unwrap();
        let id = connection.connection_id;
        let error = registry.apply(ConnectionAction::Select(id.clone())).err().unwrap();
        assert_eq!(error.status, StatusCode::NOT_IMPLEMENTED);
        let ConnectionReply::List(saved) = registry.apply(ConnectionAction::List).unwrap() else {
            panic!("expected saved connections");
        };
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].inference_available, Some(false));
        assert!(matches!(
            registry.apply(ConnectionAction::Disconnect(id)).unwrap(),
            ConnectionReply::Removed(true)
        ));
    }
}

use super::*;
use axum::{
    Extension,
    body::Body,
    http::{Method, Request},
};
use serde_json::json;
use tower::ServiceExt;
use vw_api_transport::TenantScope;

const PLAN: &str = "umans-ai-coding-plan";
const WALLET: &str = "umans-ai";
const KEY: &str = "fixture-umans-key";

#[tokio::test]
async fn model_connection_umans_coding_gateway_rejects_retired_plan() {
    use crate::gateway::api::handlers::{auth, provider};

    let home = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(home.path()).unwrap();
    let app = provider::router::<()>()
        .merge(auth::router())
        .layer(Extension(TenantScope::default()))
        .layer(Extension(database));

    for (method, path, input) in [
        (
            Method::POST,
            "/provider/connections".to_owned(),
            json!({"provider_id": PLAN, "method_id": API_KEY_METHOD_ID, "input": {"key": KEY}}),
        ),
        (
            Method::POST,
            "/provider/connections".to_owned(),
            json!({"provider_id": PLAN, "method_id": environment_key::METHOD_ID, "input": {}}),
        ),
        (Method::PUT, format!("/auth/{PLAN}"), json!({"type": "api", "key": KEY})),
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
        assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
        let bytes = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
        let body = String::from_utf8_lossy(&bytes);
        assert!(body.contains("Umans AI Coding Plan subscriptions ended on August 1, 2026"));
        assert!(!body.contains(KEY));
    }
}

#[tokio::test]
async fn model_connection_umans_coding_catalog_blocks_only_retired_provider() {
    use crate::provider::model_catalog::{ConnectionCatalog, read_connections};

    let mut providers = provider_model_cache::bundled_models("umans_coding");
    providers.retain(|id, _| id == PLAN || id == WALLET);
    for id in [PLAN, WALLET] {
        assert!(providers[id].models.contains_key("umans-coder"));
    }
    let snapshot = provider_model_cache::ModelsSnapshot { providers, fetched_at: None };
    let config = crate::config::Config::default();
    let target = manual_key::target(&config, &snapshot, WALLET).unwrap();
    assert_eq!(target.url, "https://api.code.umans.ai/v1");
    assert_eq!(target.adapter, "openai-compatible");

    let catalog = read_connections(config, false, false).await.unwrap();
    assert!(matches!(catalog.get(PLAN), Some(ConnectionCatalog::Unavailable)));
}

#[tokio::test]
async fn model_connection_umans_coding_hides_methods_and_preserves_saved_key_removal() {
    let home = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(home.path()).unwrap();
    let store = ConnectionStore::new(database.clone(), home.path()).unwrap();
    let registry = Registry {
        context: ConnectionContext::default(),
        database,
        store,
        providers: vec![PLAN.into(), WALLET.into()],
    };
    let methods = agent_env::provide_with(
        [
            ("UMANS_AI_CODING_PLAN_API_KEY".into(), KEY.into()),
            ("UMANS_AI_API_KEY".into(), KEY.into()),
        ]
        .into(),
        || registry.methods(),
    );
    assert!(methods.iter().all(|row| row.provider_id != PLAN));
    for method in [API_KEY_METHOD_ID, environment_key::METHOD_ID] {
        assert!(methods.iter().any(|row| row.provider_id == WALLET && row.method_id == method));
    }

    let saved =
        registry.store.save_api_key(&registry.owner(), PLAN, API_KEY_METHOD_ID, KEY, true).unwrap();
    let id = saved.connection_id;
    let error = registry.apply(ConnectionAction::Select(id.clone())).err().unwrap();
    assert_eq!(error.status, StatusCode::NOT_IMPLEMENTED);
    let ConnectionReply::List(saved) = registry.apply(ConnectionAction::List).unwrap() else {
        panic!("expected saved connections");
    };
    assert_eq!(saved[0].inference_available, Some(false));
    let binding = model_transport::ConnectionRelayIdentity {
        relay: model_transport::RelayIdentity {
            tenant: TenantScope::default(),
            project: "fixture-project".into(),
            session: "fixture-session".into(),
            provider: PLAN.into(),
            model: "umans-coder".into(),
            generation: 0,
        },
        connection_id: id.clone(),
        revision: "fixture-revision".into(),
    };
    assert!(matches!(
        relay::credential(&binding, String::new()).await,
        Err(StatusCode::NOT_IMPLEMENTED)
    ));
    assert!(matches!(
        registry.apply(ConnectionAction::Disconnect(id)).unwrap(),
        ConnectionReply::Removed(true)
    ));
}

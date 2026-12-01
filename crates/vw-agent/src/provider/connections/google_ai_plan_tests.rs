use super::*;
use axum::{Extension, body::Body, http::Request};
use tower::ServiceExt;
use vw_api_transport::TenantScope;

#[tokio::test]
async fn model_connection_google_ai_plan_gateway_reports_missing_authorization() {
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
                    r#"{"provider_id":"google-ai-plan","method_id":"google-ai-plan","input":{}}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
    let body = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
    assert!(String::from_utf8_lossy(&body).contains("requires Google approval for ShiJu"));
}

#[test]
fn model_connection_google_ai_plan_keeps_gemini_api_key_available() {
    let home = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(home.path()).unwrap();
    let store = ConnectionStore::new(database.clone(), home.path()).unwrap();
    let registry = Registry {
        context: ConnectionContext::default(),
        database,
        store,
        providers: vec!["google".into()],
    };
    let methods = registry.methods();

    assert!(
        methods.iter().any(|method| {
            method.provider_id == "google" && method.method_id == API_KEY_METHOD_ID
        })
    );
    assert!(methods.iter().all(|method| method.method_id != "google-ai-plan"));
}

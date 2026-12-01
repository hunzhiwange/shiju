use super::*;
use axum::{body::{Body, to_bytes}, http::{Request, StatusCode}, response::Response};
use tower::ServiceExt;

async fn send(app: &Router, method: &str, uri: &str, body: serde_json::Value) -> Response {
    app.clone().oneshot(
        Request::builder().method(method).uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap(),
    ).await.unwrap()
}

async fn json(response: Response) -> serde_json::Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 256 * 1024).await.unwrap()).unwrap()
}

struct TestHost;

impl ProviderHost for TestHost {
    fn settings_provider_list(_: bool) -> HostFuture<Result<SettingsProviderList, provider::provider::CatalogError>> {
        Box::pin(async { Ok(Default::default()) })
    }

    fn resolve_directory(_: &InstanceQuery, _: &HeaderMap) -> String {
        "/test".into()
    }

    fn with_context<T: Send + 'static>(
        _: TenantScope,
        _: String,
        action: impl FnOnce() -> HostFuture<Result<T, ApiError>> + Send + 'static,
    ) -> HostFuture<Result<T, ApiError>> {
        action()
    }
}

#[tokio::test]
async fn model_connections_management_routes_and_legacy_unsupported() {
    let app = Router::new().nest("/v1", router::<(), TestHost>())
        .layer(Extension(TenantScope::default()));
    let response = send(&app, "GET", "/v1/provider/connections", serde_json::Value::Null).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json(response).await, serde_json::json!([]));

    let response = send(&app, "POST", "/v1/provider/openai/oauth/authorize", serde_json::json!({"method": 0})).await;
    assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
}

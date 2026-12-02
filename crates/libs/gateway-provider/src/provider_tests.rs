// 覆盖提供商目录与路由契约。

use super::*;
use axum::body::Body;
use axum::extract::Query;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use tower::ServiceExt;

#[test]
fn router_builds_with_unit_state() {
    let _ = router::<()>();
}

#[tokio::test]
async fn provider_list_returns_defaults_and_sorted_connections() {
    let temp = tempfile::tempdir().expect("tempdir");

    let Json(response) = provider_list(
        Extension(TenantScope::default()),
        Query(InstanceQuery {
            directory: Some(temp.path().to_string_lossy().to_string()),
            refresh: false,
        }),
        HeaderMap::new(),
    )
    .await
    .expect("providers should list");

    assert!(response.all.iter().all(|provider| provider.key.is_none()));
    assert!(response.connected.is_sorted());

    let expected_defaults = response
        .all
        .iter()
        .filter_map(|provider_info| {
            let models = provider::provider::sort(
                provider_info.models.values().cloned().collect::<Vec<_>>(),
            );
            models.first().map(|model| (provider_info.id.clone(), model.id.clone()))
        })
        .collect::<HashMap<_, _>>();

    assert_eq!(response.default, expected_defaults);
}

#[tokio::test]
async fn router_does_not_expose_retired_provider_auth_routes() {
    let app = router::<()>().layer(Extension(TenantScope::default()));
    for (method, path) in [
        (Method::GET, "/provider/auth"),
        (Method::POST, "/provider/custom/oauth/authorize"),
        (Method::POST, "/provider/custom/oauth/callback"),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(axum::http::header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"method":0}"#))
            .expect("request should build");
        let response = app.clone().oneshot(request).await.expect("route should respond");
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
    }
}

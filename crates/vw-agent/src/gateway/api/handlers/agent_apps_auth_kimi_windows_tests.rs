use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use tower::ServiceExt;

#[tokio::test]
async fn windows_kimi_login_route_requires_gateway_credential_bound_user_before_host_access() {
    let router = super::router(None, "unused", None);
    let response = router.oneshot(Request::get(
        "/v1/agent-apps/auth/kimi/windows-terminal/unknown?host_id=local&service=kimi_oauth")
        .header("X-Platform-ID", "platform")
        .header("X-Company-ID", "company")
        .header("X-User-ID", "unbound-user")
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

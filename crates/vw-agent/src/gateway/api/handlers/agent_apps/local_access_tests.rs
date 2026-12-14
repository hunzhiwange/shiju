use axum::http::StatusCode;

#[tokio::test]
async fn local_apps_default_router_loads_new_private_grant_without_restart_or_env() {
    use axum::{body::Body, http::Request, middleware};
    use tower::ServiceExt;
    if let Some(home) = std::env::var_os("SHIJU_LOCAL_APPS_TEST_CHILD") {
        assert!(std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").is_none());
        let app = crate::gateway::router::handler_router()
            .layer(middleware::from_fn(crate::gateway::middleware::tenant_scope_middleware));
        let request = |_token: &str| {
            Request::builder()
                .uri("/agent-apps/native-cli/codex?targetHostId=desktop-local")
                .header("x-platform-id", "p")
                .header("x-company-id", "c")
                .body(Body::empty())
                .unwrap()
        };
        assert_eq!(
            app.clone().oneshot(request(&"0".repeat(64))).await.unwrap().status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
        let credentials =
            local_app_auth::initialize(std::path::Path::new(&home), "p", "c").unwrap();
        assert_eq!(
            app.clone().oneshot(request(&credentials.token)).await.unwrap().status(),
            StatusCode::OK
        );
        assert_eq!(
            app.oneshot(request(&"0".repeat(64))).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "gateway::api::handlers::agent_apps::local_access_tests::local_apps_default_router_loads_new_private_grant_without_restart_or_env", "--nocapture"])
        .env("SHIJU_LOCAL_APPS_TEST_CHILD", home.path())
        .env("VIBEWINDOW_TEST_HOME", home.path())
        .env_remove("SHIJU_AGENT_APPS_ACCESS_FILE")
        .status().unwrap();
    assert!(status.success());
}

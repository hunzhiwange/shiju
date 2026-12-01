use super::*;

#[tokio::test]
async fn model_connections_catalog_requires_reselection_for_missing_saved_default() {
    let _env_lock = global_async_env_lock().lock().await;
    ensure_host();
    let home = TempDir::new().unwrap();
    let config_dir = home.path().join("config");
    let _home = EnvGuard::set("HOME", home.path().as_os_str());
    let _config_dir = EnvGuard::set("VIBEWINDOW_CONFIG_DIR", config_dir.as_os_str());
    let _workspace = EnvGuard::unset("VIBEWINDOW_WORKSPACE");
    config::update(serde_json::json!({
        "default_model": "catalog-missing/removed",
        "providers": {"catalog-missing": {
            "api": "https://example.test/v1", "models": {"available": {"status": "active"}}
        }}
    }))
    .await
    .unwrap();
    invalidate_cache().await;
    let error = default_model().await.expect_err("removed model must require reselection");
    assert!(error.contains("重新选择"), "{error}");
}

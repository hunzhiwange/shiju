//! 验证全局配置客户端的读取、局部更新与嵌套路径映射。
//!
//! 重点约束租户信息只通过请求头传递，并覆盖缺失值、编解码失败和网关错误。

use serde::Deserialize;
use serde_json::{Value, json};
use {
    vw_api_transport::id::COMPANY_ID_HEADER,
    vw_api_transport::id::PLATFORM_ID_HEADER,
    vw_api_transport::id::TenantScope,
};

use crate::test_support;

#[derive(Debug, Deserialize)]
struct AcpConfig {
    agent: String,
}

#[tokio::test]
async fn config_api_uses_config_scope_routes() {
    let server = test_support::server(vec![
        (200, json!({"dashboard": true})),
        (200, json!({"status": "ok"})),
        (200, json!({"providers": [], "default": {}})),
    ]);

    assert!(
        server.client().dashboard_config_get().await.expect("dashboard get")["dashboard"]
            .as_bool()
            .expect("dashboard flag")
    );
    assert_eq!(
        server
            .client()
            .dashboard_config_put(&json!({"default_model": "o3"}))
            .await
            .expect("dashboard put")["status"],
        "ok"
    );
    assert!(
        server
            .client()
            .config_providers(Some("/tmp/project"))
            .await
            .expect("provider catalog")["providers"]
            .is_array()
    );

    let request = server.take_request();
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, "/v1/dashboard/config");
    let request = server.take_request();
    assert_eq!(request.method, "PUT");
    assert_eq!(request.path, "/v1/dashboard/config");
    assert_eq!(request.body, json!({"default_model": "o3"}));
    let request = server.take_request();
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, "/v1/config/providers?directory=%2Ftmp%2Fproject");
    server.join();
}

#[tokio::test]
async fn tenant_global_config_api_uses_endpoint_scope_headers_without_tenant_path() {
    let tenant = TenantScope::new("platform / east", "company#one").expect("tenant");
    let server = test_support::server_with_tenant_scope(
        vec![(200, json!({"tenant": true})), (200, json!({}))],
        tenant.clone(),
    );

    assert!(
        server.client().tenant_global_config_get(&tenant).await.expect("tenant config")["tenant"]
            .as_bool()
            .unwrap()
    );
    server
        .client()
        .tenant_global_config_patch(&tenant, &json!({"default_provider": "tenant-provider"}))
        .await
        .expect("tenant patch");

    let request = server.take_request();
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, "/v1/global/config");
    assert_eq!(request.header(PLATFORM_ID_HEADER), Some("platform / east"));
    assert_eq!(request.header(COMPANY_ID_HEADER), Some("company#one"));
    let request = server.take_request();
    assert_eq!(request.method, "PATCH");
    assert_eq!(request.path, "/v1/global/config");
    assert_eq!(request.body, json!({"default_provider": "tenant-provider"}));
    server.join();
}

#[tokio::test]
async fn tenant_global_config_api_rejects_scope_that_conflicts_with_gateway_endpoint() {
    let server = test_support::server_with_tenant_scope(
        Vec::new(),
        TenantScope::new("platform-a", "company-a").expect("endpoint tenant"),
    );
    let conflicting = TenantScope::new("platform-b", "company-b").expect("request tenant");

    let error = server
        .client()
        .tenant_global_config_get(&conflicting)
        .await
        .expect_err("conflicting tenant scope should be rejected before sending");

    assert!(error.contains("does not match gateway endpoint tenant scope"));
    server.join();
}

#[tokio::test]
async fn config_api_reads_patches_and_maps_nested_global_paths() {
    let server = test_support::server(vec![
        (200, json!({"model": "gpt"})),
        (200, json!({"model": "o3"})),
        (200, json!({"global": true})),
        (200, json!({})),
        (200, json!({"agent": "codex"})),
        (200, json!({"app_ui": {"system_settings": {"theme": "dark"}}})),
        (200, json!({})),
        (200, json!({"app_ui": {}})),
    ]);

    assert_eq!(
        server.client().config_get(Some("/tmp/project")).await.expect("config")["model"],
        "gpt"
    );
    assert_eq!(
        server
            .client()
            .config_patch(Some("/tmp/project"), &json!({"model": "o3"}))
            .await
            .expect("patch")["model"],
        "o3"
    );
    assert!(
        server.client().global_config_get().await.expect("global")["global"].as_bool().unwrap()
    );
    server.client().global_config_patch(&json!({"x": 1})).await.expect("global patch");
    let acp: AcpConfig = server.client().global_acp_config_get().await.expect("acp");
    assert_eq!(acp.agent, "codex");
    assert_eq!(
        server
            .client()
            .global_config_get_path(&["app_ui", "system_settings", "theme"])
            .await
            .expect("path"),
        Some(json!("dark"))
    );
    server
        .client()
        .global_config_patch_path(&["app_ui", "system_settings"], json!({"theme": "light"}))
        .await
        .expect("patch path");
    assert_eq!(
        server
            .client()
            .global_config_get_path(&["app_ui", "system_settings"])
            .await
            .expect("missing path"),
        None
    );

    assert!(server.take_request().path.contains("/v1/config?directory=%2Ftmp%2Fproject"));
    let request = server.take_request();
    assert_eq!(request.method, "PATCH");
    assert!(request.path.contains("/v1/config?directory=%2Ftmp%2Fproject"));
    assert_eq!(request.body["model"], "o3");
    assert_eq!(server.take_request().path, "/v1/global/config");
    assert_eq!(server.take_request().path, "/v1/global/config");
    assert_eq!(server.take_request().path, "/v1/global/config/acp");
    assert_eq!(server.take_request().path, "/v1/global/config");
    let request = server.take_request();
    assert_eq!(request.method, "PATCH");
    assert_eq!(request.body, json!({"app_ui": {"system_settings": {"theme": "light"}}}));
    assert_eq!(server.take_request().path, "/v1/global/config");
    server.join();
}

#[tokio::test]
async fn config_patch_without_directory_uses_unscoped_endpoint() {
    let server = test_support::server(vec![(200, json!({"model": "o4-mini"}))]);

    let response =
        server.client().config_patch(None, &json!({"model": "o4-mini"})).await.expect("patch");

    assert_eq!(response["model"], "o4-mini");
    let request = server.take_request();
    assert_eq!(request.method, "PATCH");
    assert_eq!(request.path, "/v1/config");
    assert_eq!(request.body, json!({"model": "o4-mini"}));
    server.join();
}

#[tokio::test]
async fn global_config_patch_path_wraps_values_and_allows_empty_path() {
    let server = test_support::server(vec![(200, json!({})), (200, json!({}))]);

    server
        .client()
        .global_config_patch_path(&["app_ui", "system_settings", "theme"], json!("dark"))
        .await
        .expect("nested patch");
    server
        .client()
        .global_config_patch_path(&[], json!({"raw": true}))
        .await
        .expect("empty path patch");

    let request = server.take_request();
    assert_eq!(request.method, "PATCH");
    assert_eq!(request.path, "/v1/global/config");
    assert_eq!(request.body, json!({"app_ui": {"system_settings": {"theme": "dark"}}}));

    let request = server.take_request();
    assert_eq!(request.method, "PATCH");
    assert_eq!(request.path, "/v1/global/config");
    assert_eq!(request.body, json!({"raw": true}));
    server.join();
}

#[tokio::test]
async fn global_config_get_path_reports_missing_and_propagates_read_errors() {
    let server =
        test_support::server(vec![(200, json!({"app_ui": {}})), (500, json!({"error": "nope"}))]);

    assert_eq!(
        server
            .client()
            .global_config_get_path(&["app_ui", "system_settings"])
            .await
            .expect("missing path"),
        None
    );
    let error = server.client().global_config_get_path(&["app_ui"]).await.expect_err("read error");

    assert!(error.contains("500"));
    assert!(error.contains("nope"));
    assert_eq!(server.take_request().path, "/v1/global/config");
    assert_eq!(server.take_request().path, "/v1/global/config");
    server.join();
}

#[tokio::test]
async fn global_acp_config_get_reports_deserialize_errors() {
    let server = test_support::server(vec![(200, json!({"agent": 123}))]);

    let error = server.client().global_acp_config_get::<AcpConfig>().await.expect_err("decode");

    assert!(error.contains("invalid type"));
    let request = server.take_request();
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, "/v1/global/config/acp");
    server.join();
}

#[tokio::test]
async fn global_config_patch_propagates_gateway_errors() {
    let server = test_support::server(vec![(500, json!({"error": "write failed"}))]);

    let error = server.client().global_config_patch(&json!({"x": 1})).await.expect_err("patch");

    assert!(error.contains("500"));
    assert!(error.contains("write failed"));
    let request = server.take_request();
    assert_eq!(request.method, "PATCH");
    assert_eq!(request.path, "/v1/global/config");
    assert_eq!(request.body, json!({"x": 1}));
    server.join();
}

#[tokio::test]
async fn agent_profile_api_preserves_catalog_query_and_patch_shape() {
    let profile = json!({"label":"Edited", "recommended_prompts":[], "enabled":false,
        "defaults":{"skills":{"mode":"fixed","value":[]}}});
    let server = test_support::server(vec![
        (200, json!([])),
        (200, json!([])),
        (200, json!([])),
        (200, json!({"agents":{"acp-claude":profile}})),
        (200, json!({"key":"custom-new"})),
    ]);
    server.client().agent_profiles(Some("/tmp/project"), true).await.unwrap();
    server.client().agent_profiles(None, false).await.unwrap();
    server.client().global_agent_profiles().await.unwrap();
    let patch = json!({"agents":{"acp-claude":profile}});
    let result = server.client().config_patch(Some("/tmp/project"), &patch).await.unwrap();
    assert_eq!(result["agents"]["acp-claude"], profile);
    let copy = server.client().agent_profile_copy(None, "acp-claude").await.unwrap();
    assert_eq!(copy["key"], "custom-new");
    assert_eq!(
        server.take_request().path,
        "/v1/agent?directory=%2Ftmp%2Fproject&include_disabled=true"
    );
    assert_eq!(server.take_request().path, "/v1/agent");
    assert_eq!(server.take_request().path, "/v1/agent?include_disabled=true&global=true");
    let request = server.take_request();
    assert_eq!(request.method, "PATCH");
    assert_eq!(request.body, patch);
    assert_eq!(server.take_request().path, "/v1/agent/acp-claude/copy");
    server.join();
}

#[tokio::test]
async fn acp_catalog_request_supports_an_older_gateway() {
    let catalog = json!({"defaults": {}, "catalog": {}, "configured": {}, "employee_enabled": true});
    let server = test_support::server(vec![(200, catalog.clone()), (404, json!(null))]);
    let client = server.client();

    assert_eq!(client.global_acp_catalog_get::<Value>().await.unwrap(), Some(catalog));
    assert_eq!(client.global_acp_catalog_get::<Value>().await.unwrap(), None);
    for _ in 0..2 {
        assert_eq!(server.take_request().path, "/v1/global/config/acp/catalog");
    }
    server.join();
}

#[tokio::test]
async fn agent_unified_selection_install_status_reads_gateway_projection() {
    let server = test_support::server(vec![(200, json!({"codex": false, "gemini": true}))]);
    let statuses = server.client().global_acp_installed_get().await.unwrap();
    assert_eq!(statuses.get("codex"), Some(&false));
    assert_eq!(statuses.get("gemini"), Some(&true));
    let request = server.take_request();
    assert_eq!(request.path, "/v1/global/config/acp/installed");
}

#[tokio::test]
async fn global_acp_defaults_get_reads_builtin_defaults_route() {
    let server = test_support::server(vec![(200, json!({"agent": "builtin"}))]);
    let defaults: AcpConfig = server.client().global_acp_defaults_get().await.unwrap();
    assert_eq!(defaults.agent, "builtin");
    let request = server.take_request();
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, "/v1/global/config/acp/defaults");
    server.join();
}

//! 验证 Provider 状态列表的项目目录作用域和错误处理。
//!
//! 目录缺失时不得生成空查询参数，以维持无作用域请求的稳定路径。

use serde_json::json;

use crate::test_support;

#[tokio::test]
async fn provider_list_reads_directory_scoped_provider_state() {
    let server = test_support::server(vec![(
        200,
        json!({
            "all": [{
                "id": "openai",
                "name": "OpenAI",
                "source": "env",
                "env": ["OPENAI_API_KEY"],
                "models": {}
            }],
            "default": {"chat": "openai"},
            "connected": ["openai"]
        }),
    )]);

    let response =
        server.client().provider_list(Some("/tmp/project")).await.expect("provider list");

    assert_eq!(response.all[0].id, "openai");
    assert_eq!(response.default["chat"], "openai");
    assert_eq!(response.connected, vec!["openai".to_string()]);
    let request = server.take_request();
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, "/v1/provider?directory=%2Ftmp%2Fproject");
    assert_eq!(request.body, serde_json::Value::Null);
    server.join();
}

#[tokio::test]
async fn provider_list_omits_directory_query_when_directory_is_none() {
    let server = test_support::server(vec![(
        200,
        json!({
            "all": [],
            "default": {},
            "connected": []
        }),
    )]);

    let response = server.client().provider_list(None).await.expect("provider list");

    assert!(response.all.is_empty());
    assert!(response.default.is_empty());
    assert!(response.connected.is_empty());
    let request = server.take_request();
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, "/v1/provider");
    server.join();
}

#[tokio::test]
async fn provider_list_refresh_preserves_the_directory_scope() {
    let server = test_support::server(vec![(
        200,
        json!({"all": [], "default": {}, "connected": []}),
    )]);

    server
        .client()
        .refresh_provider_list_for_directory(Some("/tmp/worktree"))
        .await
        .expect("refresh provider list");

    let request = server.take_request();
    assert_eq!(request.path, "/v1/provider?directory=%2Ftmp%2Fworktree&refresh=true");
    server.join();
}

#[tokio::test]
async fn provider_list_surfaces_error_for_non_success_status() {
    let server = test_support::server(vec![(404, json!({"error": "missing"}))]);

    let error =
        server.client().provider_list(Some("/tmp/project")).await.expect_err("expected error");

    assert!(!error.is_empty(), "error message should not be empty: {error}");
    server.join();
}

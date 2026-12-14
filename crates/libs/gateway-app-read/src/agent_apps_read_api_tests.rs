use super::{AgentAppsReadError, test_support};
use gateway_endpoint::{GatewayAuth, GatewayEndpoint};
use serde_json::json;
use vw_api_transport::id::TenantScope;

const PATH: &str = "/v1/external-sessions/catalog";

#[tokio::test]
async fn cc_apps_read_sdk_roundtrip_success_and_query_encoding() {
    let payload = json!({"items":[]});
    let server = test_support::server_with_tenant_scope(
        vec![(200, payload.clone())],
        TenantScope::new("p", "c").unwrap(),
    );
    let client = test_support::client(
        server
            .client()
            .transport.endpoint()
            .clone()
            .with_auth(GatewayAuth { skey: Some("read-token".into()) }),
    )
    .unwrap();
    let result: serde_json::Value = client.agent_apps_read_request(
        PATH, &[("targetHostId", "主机 /?&#%+".into())], None,
    ).await.unwrap();
    assert_eq!(result, payload);
    let request = server.take_request();
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, format!("{PATH}?targetHostId=%E4%B8%BB%E6%9C%BA+%2F%3F%26%23%25%2B"));
    assert_eq!(request.header("authorization"), Some("Bearer read-token"));
    assert_eq!(request.header("x-platform-id"), Some("p"));
    assert_eq!(request.header("x-company-id"), Some("c"));
    assert_eq!(request.body, serde_json::Value::Null);
    server.join();
}

#[tokio::test]
async fn cc_apps_read_sdk_roundtrip_preserves_errors() {
    for status in [400, 401, 403, 404, 501, 503] {
        let body =
            json!({"code":"host_unavailable","message":"主机不可用","details":{"retry":false}});
        let server = test_support::server(vec![(status, body.clone())]);
        assert_eq!(
            server.client().agent_apps_read_request::<serde_json::Value>(PATH, &[("targetHostId", "remote".into())], None).await.unwrap_err(),
            AgentAppsReadError::Http { status, body }
        );
        assert!(server.take_request().path.contains("targetHostId=remote"));
        server.join();
    }
    let server = test_support::server_raw(vec![(503, String::new())]);
    assert_eq!(
        server.client().agent_apps_read_request::<serde_json::Value>(PATH, &[], None).await.unwrap_err(),
        AgentAppsReadError::Http { status: 503, body: json!("") }
    );
    server.join();
}

#[tokio::test]
async fn cc_apps_read_sdk_roundtrip_rejects_invalid_payload_and_unreachable_gateway() {
    let server = test_support::server(vec![(200, json!({"unexpected":true}))]);
    assert!(matches!(
        server.client().agent_apps_read_request::<Vec<String>>(PATH, &[], None).await,
        Err(AgentAppsReadError::Decode(_))
    ));
    server.join();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let client = test_support::client(GatewayEndpoint::new("127.0.0.1", port)).unwrap();
    assert!(matches!(
        client.agent_apps_read_request::<Vec<String>>(PATH, &[], None).await,
        Err(AgentAppsReadError::Transport(_))
    ));
}

#[tokio::test]
async fn external_session_authorized_read_keeps_credential_scoped() {
    let server = test_support::server(vec![
        (200, json!({"items":[]})),
        (307, json!({"message":"redirect refused"})),
    ]);
    server
        .client()
        .agent_apps_read_request::<serde_json::Value>(PATH, &[], Some("fixture-application-grant"))
        .await
        .unwrap();
    let request = server.take_request();
    assert_eq!(request.header("x-agent-apps-token"), Some("fixture-application-grant"));
    assert!(request.body.is_null());
    assert!(matches!(
        server
            .client()
            .agent_apps_read_request::<serde_json::Value>(PATH, &[], Some("fixture-application-grant"))
            .await,
        Err(AgentAppsReadError::Http { status: 307, .. })
    ));
    assert_eq!(
        server.take_request().header("x-agent-apps-token"),
        Some("fixture-application-grant")
    );
    server.join();
    let server = test_support::server(vec![(200, json!({"items":[]}))]);
    server.client().agent_apps_read_request::<serde_json::Value>(PATH, &[], None).await.unwrap();
    assert_eq!(server.take_request().header("x-agent-apps-token"), None);
    server.join();
}

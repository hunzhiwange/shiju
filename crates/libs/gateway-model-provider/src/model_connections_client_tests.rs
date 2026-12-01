use crate::test_support;
use serde_json::json;

#[tokio::test]
async fn model_connections_client_lists_scoped_summaries() {
    let server = test_support::server(vec![(200, json!([]))]);
    let summaries = server.client().provider_connections(Some("/tmp/project")).await.unwrap();
    assert!(summaries.is_empty());
    let request = server.take_request();
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, "/v1/provider/connections?directory=%2Ftmp%2Fproject");
    server.join();
}

#[tokio::test]
async fn model_connections_client_preserves_scoped_mutation_contract() {
    let connection = json!({
        "connection_id":"profile/session",
        "provider_id":"openai",
        "method_id":"api-key",
        "selected":true
    });
    let server = test_support::server(vec![
        (200, json!({"state":"connected", "connection":connection.clone()})),
        (200, connection),
        (200, json!(true)),
    ]);
    let client = server.client();
    let create = crate::ProviderConnectRequest {
        provider_id: "openai".into(),
        method_id: "api-key".into(),
        input: json!({"key":"only-in-request-body"}),
    };
    let connected = client.connect_provider(Some("/tmp/project"), &create).await.unwrap();
    assert!(matches!(connected, crate::ProviderConnectResult::Connected { .. }));
    let sent = server.take_request();
    assert_eq!(sent.path, "/v1/provider/connections?directory=%2Ftmp%2Fproject");
    assert_eq!(
        sent.body,
        json!({
            "provider_id":"openai", "method_id":"api-key", "input":{"key":"only-in-request-body"}
        })
    );

    let selected = client.select_provider_connection(None, "profile/session").await.unwrap();
    assert!(selected.selected);
    let sent = server.take_request();
    assert_eq!(sent.method, "POST");
    assert_eq!(sent.path, "/v1/provider/connections/profile%2Fsession/select");
    assert!(sent.body.is_null());

    assert!(client.disconnect_provider(None, "profile/session").await.unwrap());
    let sent = server.take_request();
    assert_eq!(sent.method, "DELETE");
    assert_eq!(sent.path, "/v1/provider/connections/profile%2Fsession");
    server.join();
}

#[tokio::test]
async fn model_connections_client_uses_same_flow_path_for_status_and_cancel() {
    let server = test_support::server(vec![
        (
            200,
            json!({"state":"pending", "flow_id":"flow-1", "expires_at_ms":2000, "retry_after_seconds":5}),
        ),
        (200, json!({"state":"cancelled"})),
    ]);
    let client = server.client();
    let pending = client.provider_connection_flow(None, "vendor-device", "flow-1").await.unwrap();
    assert!(matches!(pending, crate::ProviderConnectionFlow::Pending { .. }));
    let polled = server.take_request();
    assert_eq!(polled.method, "GET");
    assert_eq!(polled.path, "/v1/provider/connections/flows/vendor-device/flow-1");
    let cancelled =
        client.cancel_provider_connection_flow(None, "vendor-device", "flow-1").await.unwrap();
    assert_eq!(cancelled, crate::ProviderConnectionFlow::Cancelled);
    let sent = server.take_request();
    assert_eq!(sent.method, "DELETE");
    assert_eq!(sent.path, polled.path);
    server.join();
}

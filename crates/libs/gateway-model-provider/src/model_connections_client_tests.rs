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

use super::test_support;
use serde_json::json;

#[tokio::test]
async fn app_read_facade_forwards_icons() {
    let server = test_support::server(vec![(200, json!([]))]);
    assert!(server.client().custom_icons_list().await.unwrap().is_empty());
    assert_eq!(server.take_request().path, "/v1/agent-apps/custom-icons");
    server.join();
}

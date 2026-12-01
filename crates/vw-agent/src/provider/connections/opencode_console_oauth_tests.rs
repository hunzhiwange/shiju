use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use vw_api_transport::TenantScope;

use super::end_to_end_tests::{Gateway, isolate};

#[cfg_attr(test, tokio::test)]
pub async fn model_connection_opencode_console_oauth_gateway_reports_unavailable() {
    if isolate("model_connection_opencode_console_oauth_gateway_reports_unavailable", |path| {
        std::fs::write(path, "{}").unwrap();
    })
    .await
    {
        return;
    }

    let gateway = Gateway::start(TenantScope::default()).await;
    let method_id = "opencode-console-oauth";
    let (status, response) = gateway
        .request(
            Method::POST,
            "/provider/connections",
            json!({"provider_id": "opencode", "method_id": method_id, "input": {}}),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED, "{response}");
    let error = response["error"].as_str().unwrap();
    assert!(error.contains("device login"));
    assert!(error.contains("workspace API key"));

    let (status, methods) =
        gateway.request(Method::GET, "/provider/connection-methods", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{methods}");
    let methods = methods.as_array().unwrap();
    assert!(methods.iter().all(|method| method["method_id"] != method_id));
    assert!(methods.iter().any(|method| {
        method["provider_id"] == "opencode" && method["method_id"] == "opencode-console-key"
    }));
}

//! Real Gateway and ordinary relay regressions independent of the library test harness.
#![cfg(not(target_arch = "wasm32"))]

use vw_agent::provider::model_connection_test_support as suite;

#[test]
fn model_connections_end_to_end_registry_covers_every_method() {
    suite::model_connections_end_to_end_registry_covers_every_method();
}

#[tokio::test]
async fn model_connections_end_to_end_gateway_denies_unavailable_methods() {
    suite::model_connections_end_to_end_gateway_denies_unavailable_methods().await;
}

#[tokio::test]
async fn model_connections_end_to_end_keys_run_in_ordinary_sessions() {
    suite::model_connections_end_to_end_keys_run_in_ordinary_sessions().await;
}

#[cfg(unix)]
#[tokio::test]
async fn model_connections_end_to_end_subscription_runs_in_ordinary_session() {
    suite::model_connections_end_to_end_subscription_runs_in_ordinary_session().await;
}

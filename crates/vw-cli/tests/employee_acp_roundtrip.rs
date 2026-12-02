#![cfg(all(any(unix, windows), feature = "employee-acp-test-support", debug_assertions))]

#[path = "../../vw-agent/tests/support/employee_acp_roundtrip.rs"]
mod employee_fixture;

#[tokio::test]
async fn employee_acp_gateway_roundtrip() {
    employee_fixture::run(std::path::Path::new(env!("CARGO_BIN_EXE_shiju"))).await;
}

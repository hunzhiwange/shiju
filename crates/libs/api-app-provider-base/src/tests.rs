use super::*;
#[test]
fn provider_write_debug_redacts_api_key() {
    let profile: AppProviderWrite = serde_json::from_value(serde_json::json!({"name":"fixture","protocol":"anthropic","apiKey":"fixture-key-only","baseUrl":"https://provider.example.test","model":"fixture"})).unwrap();
    assert!(!format!("{profile:?}").contains("fixture-key-only"));

}

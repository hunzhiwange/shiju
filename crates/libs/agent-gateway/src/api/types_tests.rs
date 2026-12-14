use super::*;

#[test]
fn integration_settings_payload_serializes_integrations() {
    let payload = IntegrationSettingsPayload {
        revision: "1".to_string(),
        active_default_provider_integration_id: None,
        integrations: Vec::new(),
    };
    let value = serde_json::to_value(payload).expect("serializable payload");

    assert_eq!(value.get("revision").and_then(|v| v.as_str()), Some("1"));
    assert_eq!(value.get("integrations").and_then(|v| v.as_array()).map(Vec::len), Some(0));
}

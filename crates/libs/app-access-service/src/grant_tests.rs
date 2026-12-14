use super::Grant;
use serde_json::json;

#[test]
fn legacy_preferences_flag_grants_no_provider_or_lifecycle_access() {
    let mut grant = json!({"platform_id":"p", "company_id":"c", "host_id":"desktop-local"});
    for value in [true, false] {
        grant["preferences_write"] = json!(value);
        let parsed: Grant = serde_json::from_value(grant.clone()).unwrap();
        assert!(!parsed.provider_config_read);
        assert!(!parsed.provider_config_write);
        assert!(parsed.actions.is_empty());
    }
    grant["preferences_write"] = json!("true");
    assert!(serde_json::from_value::<Grant>(grant).is_err());
}

#[test]
fn unknown_grant_fields_still_fail_validation() {
    let grant = json!({
        "platform_id":"p", "company_id":"c", "host_id":"desktop-local",
        "preferences_write":true, "provider_config_wirte":true
    });
    assert!(serde_json::from_value::<Grant>(grant).is_err());
}

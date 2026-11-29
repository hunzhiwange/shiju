//! 验证请求权限选项及代理配置快照的局部规则。

#[test]
fn full_access_option_enables_request_full_access() {
    let options = serde_json::json!({ "full_access": true });

    assert!(super::request_full_access_enabled(&options));
}

#[test]
fn missing_full_access_option_defaults_to_disabled() {
    let options = serde_json::json!({});

    assert!(!super::request_full_access_enabled(&options));
}

#[test]
fn false_full_access_option_does_not_enable_request_full_access() {
    let options = serde_json::json!({ "full_access": false });

    assert!(!super::request_full_access_enabled(&options));
}

#[test]
fn non_boolean_full_access_option_defaults_to_disabled() {
    let options = serde_json::json!({ "full_access": "true" });

    assert!(!super::request_full_access_enabled(&options));
}

#[test]
fn non_object_full_access_options_default_to_disabled() {
    assert!(!super::request_full_access_enabled(&serde_json::json!(true)));
    assert!(!super::request_full_access_enabled(&serde_json::Value::Null));
}

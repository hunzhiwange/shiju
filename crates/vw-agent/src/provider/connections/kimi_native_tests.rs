use model_types::ProviderConnectionKind;

#[test]
fn model_connection_kimi_native_advertises_device_login_separately_from_plan_keys() {
    let method = super::Method::resolve("kimi-native-device").expect("native Kimi gateway method");
    assert_eq!(method.kind, ProviderConnectionKind::DeviceCode);
    assert!(method.capabilities.contains(&"native-account"));
    assert!(!method.capabilities.contains(&"inference"));
    assert_eq!(
        super::Method::resolve(super::kimi_code::METHOD_ID).unwrap().kind,
        ProviderConnectionKind::ApiKey
    );
}

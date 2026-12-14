use crate::settings::{
    AutonomyLevelDto, NetworkAccessDto, ProxySettingsDto,
    SecuritySettingsPatchDto,
};
use serde_json::json;

#[test]
fn settings_patches_omit_unset_fields_and_keep_policy_names() {
    let security: SecuritySettingsPatchDto =
        serde_json::from_value(json!({})).expect("valid patch");
    assert_eq!(security.autonomy_level, None);
    assert_eq!(security.network_access, None);

    let patch = SecuritySettingsPatchDto { sandbox_enabled: Some(true), ..Default::default() };
    assert_eq!(
        serde_json::to_value(patch).expect("serialize"),
        json!({ "sandbox_enabled": true })
    );

    assert!(!ProxySettingsDto::default().enabled);
    assert_eq!(serde_json::to_value(AutonomyLevelDto::Strict).expect("serialize"), json!("strict"));
    assert_eq!(serde_json::to_value(NetworkAccessDto::Deny).expect("serialize"), json!("deny"));
}

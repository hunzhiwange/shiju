use std::str::FromStr;

#[test]
fn parses_autonomy_levels_and_identity_defaults() {
    assert_eq!(super::AutonomyLevel::from_str("readonly").unwrap(), super::AutonomyLevel::ReadOnly);
    assert_eq!(
        super::AutonomyLevel::from_str("read_only").unwrap(),
        super::AutonomyLevel::ReadOnly
    );
    assert_eq!(
        super::AutonomyLevel::from_str("supervised").unwrap(),
        super::AutonomyLevel::Supervised
    );
    assert!(super::AutonomyLevel::from_str("invalid").is_err());

    let identity = super::IdentityConfig::default();
    assert_eq!(identity.format, "openclaw");
    assert!(identity.aieos_path.is_none());
}

#[test]
fn autonomy_defaults_allow_full_access() {
    let defaulted = super::AutonomyConfig::default();
    let deserialized: super::AutonomyConfig = serde_json::from_str("{}").unwrap();

    for autonomy in [&defaulted, &deserialized] {
        assert_eq!(autonomy.level, super::AutonomyLevel::Full);
        assert!(!autonomy.workspace_only);
        assert!(!autonomy.require_approval_for_medium_risk);
        assert!(!autonomy.block_high_risk_commands);
        assert_eq!(autonomy.shell_redirect_policy, super::ShellRedirectPolicy::Allow);
        assert!(autonomy.auto_approve.contains(&"file_read".to_string()));
    }

    let serialized = serde_json::to_value(&defaulted).unwrap();
    assert_eq!(serialized["shell_redirect_policy"], "allow");
    let round_tripped: super::AutonomyConfig = serde_json::from_value(serialized).unwrap();
    assert_eq!(round_tripped.shell_redirect_policy, super::ShellRedirectPolicy::Allow);
}

#[test]
fn autonomy_explicit_restrictive_values_remain_supported() {
    let autonomy: super::AutonomyConfig = serde_json::from_str(
        r#"{
            "level": "supervised",
            "workspace_only": true,
            "require_approval_for_medium_risk": true,
            "block_high_risk_commands": true,
            "shell_redirect_policy": "block"
        }"#,
    )
    .unwrap();

    assert_eq!(autonomy.level, super::AutonomyLevel::Supervised);
    assert!(autonomy.workspace_only);
    assert!(autonomy.require_approval_for_medium_risk);
    assert!(autonomy.block_high_risk_commands);
    assert_eq!(autonomy.shell_redirect_policy, super::ShellRedirectPolicy::Block);
}

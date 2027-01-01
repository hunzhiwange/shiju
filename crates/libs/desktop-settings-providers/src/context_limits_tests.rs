use super::ScaledLimits;
use crate::state::{CustomProviderModelModalState, ModelLimitDefaults};

#[test]
fn scaled_limits_supports_both_shrinking_and_expanding_for_single_model() {
    let mut modal = CustomProviderModelModalState {
        context_limit: "50".into(),
        input_limit: "9".into(),
        output_limit: "18".into(),
        context_target: "500".into(),
        ..Default::default()
    };
    let expanded = modal.scaled_limits().expect("expand should succeed");
    assert_eq!(expanded, ScaledLimits { context: 500, input: Some(90), output: Some(180) });
    expanded.apply(&mut modal.context_limit, &mut modal.input_limit, &mut modal.output_limit);
    assert_eq!(
        (modal.context_limit.as_str(), modal.input_limit.as_str(), modal.output_limit.as_str()),
        ("500", "90", "180")
    );

    modal.context_target = "50".into();
    let shrunk = modal.scaled_limits().expect("shrink should succeed");
    assert_eq!(shrunk, ScaledLimits { context: 50, input: Some(9), output: Some(18) });
}

#[test]
fn scaled_limits_rejects_invalid_or_unchanged_targets_and_preserves_empty_fields() {
    for target in ["", "abc", "0", "1", "50"] {
        assert!(ScaledLimits::calculate(target, "50", "9", "18", true).is_none());
    }
    assert!(ScaledLimits::calculate("100", "50", "9", "18", false).is_none());

    let partial = ScaledLimits::calculate("200", "100", "", "0", true).unwrap();
    assert_eq!(partial, ScaledLimits { context: 200, input: None, output: Some(0) });
}

#[test]
fn reset_limits_restores_defaults_or_clears_when_no_baseline_exists() {
    let mut with_defaults = CustomProviderModelModalState {
        context_limit: "50".into(),
        input_limit: "9".into(),
        output_limit: "18".into(),
        context_target: "1".into(),
        default_limits: Some(ModelLimitDefaults {
            context_limit: "200000".into(),
            input_limit: "190000".into(),
            output_limit: "10000".into(),
        }),
        ..Default::default()
    };
    assert!(with_defaults.can_reset_limits());
    assert!(with_defaults.reset_limits());
    assert_eq!(with_defaults.context_limit, "200000");
    assert_eq!(with_defaults.input_limit, "190000");
    assert_eq!(with_defaults.output_limit, "10000");
    assert!(with_defaults.context_target.is_empty());
    assert!(!with_defaults.can_reset_limits());

    let mut without_defaults = CustomProviderModelModalState {
        context_limit: "50".into(),
        input_limit: "9".into(),
        output_limit: "18".into(),
        context_target: "1".into(),
        default_limits: None,
        ..Default::default()
    };
    assert!(without_defaults.can_reset_limits());
    assert!(without_defaults.reset_limits());
    assert!(without_defaults.context_limit.is_empty());
    assert!(without_defaults.input_limit.is_empty());
    assert!(without_defaults.output_limit.is_empty());
    assert!(without_defaults.context_target.is_empty());
    assert!(!without_defaults.can_reset_limits());
}

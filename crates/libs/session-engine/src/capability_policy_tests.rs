use super::{CapabilityPolicyResolution, resolve_skill_capabilities};
use config_agent::DelegateCapabilityPolicy;

#[test]
fn skill_capability_policy_resolves_both_modes_without_model_self_authorization() {
    let skills = ["review", "rustcodegraph", "disabled"];
    let strict_skills = resolve_skill_capabilities(
        skills,
        [" review "],
        ["rustcodegraph"],
        DelegateCapabilityPolicy::Strict,
        ["disabled"],
    );
    assert_eq!(strict_skills, CapabilityPolicyResolution::new(["review"], ["review"]));

    let unrestricted_skills = resolve_skill_capabilities(
        skills,
        std::iter::empty::<&str>(),
        std::iter::empty::<&str>(),
        DelegateCapabilityPolicy::Unrestricted,
        ["disabled"],
    );
    assert_eq!(
        unrestricted_skills,
        CapabilityPolicyResolution::new(["review", "rustcodegraph"], std::iter::empty::<&str>(),)
    );
}

#[test]
fn codex_skills_defaults_disabled_ids_stay_outside_strict_and_unrestricted_capabilities() {
    for policy in [DelegateCapabilityPolicy::Strict, DelegateCapabilityPolicy::Unrestricted] {
        let resolution = resolve_skill_capabilities(
            ["review", "disabled"],
            [" REVIEW ", "disabled"],
            ["disabled"],
            policy,
            ["disabled"],
        );
        assert_eq!(resolution, CapabilityPolicyResolution::new(["review"], ["review"]));
    }
    let resolution = resolve_skill_capabilities(
        ["review"],
        std::iter::empty::<&str>(),
        ["review"],
        DelegateCapabilityPolicy::Strict,
        std::iter::empty::<&str>(),
    );
    assert_eq!(
        resolution,
        CapabilityPolicyResolution::new(std::iter::empty::<&str>(), std::iter::empty::<&str>())
    );
}

#[test]
fn agent_config_cleanup_fixed_empty_keeps_visible_strict_boundary() {
    let available = vec!["allowed".into(), "outside".into()];
    let boundary = vec!["allowed".into()];
    for defaults in [vec![], vec!["allowed".into()]] {
        let result = super::resolve_skill_defaults(
            &available,
            &boundary,
            &defaults,
            DelegateCapabilityPolicy::Strict,
        );
        assert_eq!(result.visible_ids, ["allowed".to_string()].into());
        assert_eq!(result.default_ids, defaults.into_iter().collect());
    }
}

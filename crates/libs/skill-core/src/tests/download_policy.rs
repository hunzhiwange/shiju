use super::*;

#[test]
fn default_download_policy_contains_required_preloaded_sources() {
    let policy = SkillDownloadPolicy::default();

    assert_eq!(
        policy.aliases.get("create-task-plans"),
        Some(&"bundled:create-task-plans".to_string())
    );
    assert_eq!(
        policy.aliases.get("do-task-plans"),
        Some(&"bundled:do-task-plans".to_string())
    );
    assert_eq!(
        policy.aliases.get("rustcodegraph"),
        Some(&"bundled:rustcodegraph".to_string())
    );
}

#[test]
fn resolve_skill_source_alias_prefers_user_and_default_aliases() {
    let mut policy = SkillDownloadPolicy::default();
    policy.aliases.insert("custom".to_string(), "https://skills.sh/acme/skills/custom".to_string());

    assert_eq!(
        resolve_skill_source_alias("custom", &policy),
        "https://skills.sh/acme/skills/custom".to_string()
    );

    assert_eq!(
        resolve_skill_source_alias("create-task-plans", &policy),
        "bundled:create-task-plans".to_string()
    );

    assert_eq!(
        resolve_skill_source_alias("https://example.com/skill.zip", &policy),
        "https://example.com/skill.zip".to_string()
    );
}

#[test]
fn host_matches_trusted_domain_supports_subdomains() {
    assert!(host_matches_trusted_domain("skills.sh", "skills.sh"));

    assert!(host_matches_trusted_domain("cdn.skills.sh", "skills.sh"));

    assert!(!host_matches_trusted_domain("evilskills.sh", "skills.sh"));
}

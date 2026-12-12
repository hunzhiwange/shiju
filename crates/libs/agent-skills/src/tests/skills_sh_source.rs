use crate::source::{normalize_skills_sh_dir_name, parse_skills_sh_source};

#[test]
fn parse_skills_sh_source_accepts_owner_repo_skill_urls() {
    let parsed = parse_skills_sh_source("https://skills.sh/vercel-labs/skills/find-skills")
        .expect("should parse skills.sh source");
    assert_eq!(parsed.owner, "vercel-labs");
    assert_eq!(parsed.repo, "skills");
    assert_eq!(parsed.skill, "find-skills");

    let parsed_with_trailing =
        parse_skills_sh_source("https://skills.sh/anthropics/skills/skill-creator/")
            .expect("should parse trailing slash");
    assert_eq!(parsed_with_trailing.owner, "anthropics");
    assert_eq!(parsed_with_trailing.repo, "skills");
    assert_eq!(parsed_with_trailing.skill, "skill-creator");
}

#[test]
fn parse_skills_sh_source_rejects_invalid_urls() {
    assert!(parse_skills_sh_source("https://skills.sh/vercel-labs/skills").is_none());
    assert!(parse_skills_sh_source("https://example.com/vercel-labs/skills/find-skills").is_none());
    assert!(parse_skills_sh_source("skills.sh/vercel-labs/skills/find-skills").is_none());
}

#[test]
fn normalize_skills_sh_dir_name_preserves_hyphens() {
    assert_eq!(normalize_skills_sh_dir_name("find-skills"), "find-skills");
    assert_eq!(normalize_skills_sh_dir_name("Skill-Creator_2"), "skill-creator_2");
}

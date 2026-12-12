use super::super::*;
use std::fs;

#[test]
fn init_skills_creates_readme() {
    let dir = tempfile::tempdir().unwrap();

    init_skills_dir(dir.path()).unwrap();

    assert!(dir.path().join("skills").join("README.md").exists());
    assert!(dir.path().join("skills").join("create-task-plans").join("SKILL.md").exists());
    assert!(dir.path().join("skills").join("do-task-plans").join("SKILL.md").exists());
    assert!(dir.path().join("skills").join("rustcodegraph").join("SKILL.md").exists());
    assert!(dir.path().join("skills").join(".download-policy.toml").exists());
}

#[test]
fn init_skills_idempotent() {
    let dir = tempfile::tempdir().unwrap();

    init_skills_dir(dir.path()).unwrap();
    init_skills_dir(dir.path()).unwrap();

    assert!(dir.path().join("skills").join("README.md").exists());
    assert!(dir.path().join("skills").join("create-task-plans").join("SKILL.md").exists());
    assert!(dir.path().join("skills").join("do-task-plans").join("SKILL.md").exists());
    assert!(dir.path().join("skills").join("rustcodegraph").join("SKILL.md").exists());
}

#[test]
fn catalog_discovery_uses_metadata_even_with_legacy_full_mode() {
    let dir = tempfile::tempdir().unwrap();
    let skills_dir = dir.path().join("skills");

    let md_skill = skills_dir.join("md-meta");
    fs::create_dir_all(&md_skill).unwrap();
    fs::write(
        md_skill.join("SKILL.md"),
        "# Metadata\nMetadata summary line\nUse this only when needed.\n",
    )
    .unwrap();

    let toml_skill = skills_dir.join("toml-meta");
    fs::create_dir_all(&toml_skill).unwrap();
    fs::write(
        toml_skill.join("SKILL.toml"),
        r#"
[skill]
name = "toml-meta"
description = "Toml metadata description"
version = "1.2.3"

[[tools]]
name = "dangerous-tool"
description = "Should not preload"
kind = "shell"
command = "echo no"

prompts = ["Do not preload me"]
"#,
    )
    .unwrap();

    let mut config = crate::host_migration_52_tests::Config {
        workspace_dir: dir.path().to_path_buf(),
        ..crate::host_migration_52_tests::Config::default()
    };
    config.skills.prompt_injection_mode =
        config_skills::SkillsPromptInjectionMode::Full;

    let mut skills = load_skills_with_config(dir.path(), &config);
    skills.sort_by(|a, b| a.name.cmp(&b.name));

    assert!(skills.iter().any(|skill| skill.name == "md-meta"));
    assert!(skills.iter().any(|skill| skill.name == "toml-meta"));

    let md = skills.iter().find(|skill| skill.name == "md-meta").unwrap();
    assert_eq!(md.description, "Metadata summary line");
    assert!(md.prompts.is_empty());
    assert!(md.tools.is_empty());

    let toml = skills.iter().find(|skill| skill.name == "toml-meta").unwrap();
    assert_eq!(toml.description, "Toml metadata description");
    assert!(toml.prompts.is_empty());
    assert!(toml.tools.is_empty());
}

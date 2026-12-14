use super::*;
use std::fs;

#[test]
fn load_empty_skills_dir() {
    let dir = tempfile::tempdir().unwrap();
    let skills = load_skills(dir.path());
    assert!(skills.is_empty());
}

#[test]
fn load_skill_from_toml() {
    let dir = tempfile::tempdir().unwrap();
    let skills_dir = dir.path().join("skills");
    let skill_dir = skills_dir.join("test-skill");
    fs::create_dir_all(&skill_dir).unwrap();

    fs::write(
        skill_dir.join("SKILL.toml"),
        r#"
[skill]
name = "test-skill"
description = "A test skill"
version = "1.0.0"
tags = ["test"]

[[tools]]
name = "hello"
description = "Says hello"
kind = "shell"
command = "echo hello"
"#,
    )
    .unwrap();

    let skills = load_skills(dir.path());

    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0].name, "test-skill");
    assert_eq!(skills[0].tools.len(), 1);
    assert_eq!(skills[0].tools[0].name, "hello");
}

#[test]
fn load_skill_from_md() {
    let dir = tempfile::tempdir().unwrap();
    let skills_dir = dir.path().join("skills");
    let skill_dir = skills_dir.join("md-skill");
    fs::create_dir_all(&skill_dir).unwrap();

    fs::write(skill_dir.join("SKILL.md"), "# My Skill\nThis skill does cool things.\n").unwrap();

    let skills = load_skills(dir.path());

    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0].name, "md-skill");
    assert!(skills[0].description.contains("cool things"));
}

#[test]
fn load_skills_with_config_compact_mode_uses_metadata_only() {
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

    let mut config = SkillRuntimeConfig {
        workspace_dir: dir.path().to_path_buf(),
        ..SkillRuntimeConfig::default()
    };
    config.skills.prompt_injection_mode = SkillsPromptInjectionMode::Compact;

    let mut skills = load_skills_with_config(dir.path(), &config);
    skills.sort_by(|a, b| a.name.cmp(&b.name));

    assert_eq!(skills.len(), 2);

    let md = skills.iter().find(|skill| skill.name == "md-meta").unwrap();
    assert_eq!(md.description, "Metadata summary line");
    assert!(md.prompts.is_empty());
    assert!(md.tools.is_empty());

    let toml = skills.iter().find(|skill| skill.name == "toml-meta").unwrap();
    assert_eq!(toml.description, "Toml metadata description");
    assert!(toml.prompts.is_empty());
    assert!(toml.tools.is_empty());
}

#[test]
fn load_nonexistent_dir() {
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("nonexistent");
    let skills = load_skills(&fake);
    assert!(skills.is_empty());
}

#[test]
fn load_ignores_files_in_skills_dir() {
    let dir = tempfile::tempdir().unwrap();
    let skills_dir = dir.path().join("skills");
    fs::create_dir_all(&skills_dir).unwrap();
    fs::write(skills_dir.join("not-a-skill.txt"), "hello").unwrap();
    let skills = load_skills(dir.path());
    assert!(skills.is_empty());
}

#[test]
fn load_ignores_dir_without_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let skills_dir = dir.path().join("skills");
    let empty_skill = skills_dir.join("empty-skill");
    fs::create_dir_all(&empty_skill).unwrap();
    let skills = load_skills(dir.path());
    assert!(skills.is_empty());
}

#[test]
fn load_multiple_skills() {
    let dir = tempfile::tempdir().unwrap();
    let skills_dir = dir.path().join("skills");

    for name in ["alpha", "beta", "gamma"] {
        let skill_dir = skills_dir.join(name);
        fs::create_dir_all(&skill_dir).unwrap();
        fs::write(skill_dir.join("SKILL.md"), format!("# {name}\nSkill {name} description.\n"))
            .unwrap();
    }

    let skills = load_skills(dir.path());
    assert_eq!(skills.len(), 3);
}

#[test]
fn toml_prefers_over_md() {
    let dir = tempfile::tempdir().unwrap();
    let skills_dir = dir.path().join("skills");
    let skill_dir = skills_dir.join("dual");
    fs::create_dir_all(&skill_dir).unwrap();

    fs::write(
        skill_dir.join("SKILL.toml"),
        "[skill]\nname = \"from-toml\"\ndescription = \"TOML wins\"\n",
    )
    .unwrap();
    fs::write(skill_dir.join("SKILL.md"), "# From MD\nMD description\n").unwrap();

    let skills = load_skills(dir.path());
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0].name, "from-toml");
}

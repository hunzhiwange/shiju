use super::*;
use std::fs;

#[test]
fn toml_skill_with_multiple_tools() {
    let dir = tempfile::tempdir().unwrap();
    let skills_dir = dir.path().join("skills");
    let skill_dir = skills_dir.join("multi-tool");
    fs::create_dir_all(&skill_dir).unwrap();

    fs::write(
        skill_dir.join("SKILL.toml"),
        r#"
[skill]
name = "multi-tool"
description = "Has many tools"
version = "2.0.0"
author = "tester"
tags = ["automation", "devops"]

[[tools]]
name = "build"
description = "Build the project"
kind = "shell"
command = "cargo build"

[[tools]]
name = "test"
description = "Run tests"
kind = "shell"
command = "cargo test"

[[tools]]
name = "deploy"
description = "Deploy via HTTP"
kind = "http"
command = "https://api.example.com/deploy"
"#,
    )
    .unwrap();

    let skills = load_skills(dir.path());

    assert_eq!(skills.len(), 1);
    let s = &skills[0];
    assert_eq!(s.name, "multi-tool");
    assert_eq!(s.version, "2.0.0");
    assert_eq!(s.author.as_deref(), Some("tester"));
    assert_eq!(s.tags, vec!["automation", "devops"]);

    assert_eq!(s.tools.len(), 3);
    assert_eq!(s.tools[0].name, "build");
    assert_eq!(s.tools[1].kind, "shell");
    assert_eq!(s.tools[2].kind, "http");
}

#[test]
fn toml_skill_minimal() {
    let dir = tempfile::tempdir().unwrap();
    let skills_dir = dir.path().join("skills");
    let skill_dir = skills_dir.join("minimal");
    fs::create_dir_all(&skill_dir).unwrap();

    fs::write(
        skill_dir.join("SKILL.toml"),
        r#"
[skill]
name = "minimal"
description = "Bare minimum"
"#,
    )
    .unwrap();

    let skills = load_skills(dir.path());

    assert_eq!(skills.len(), 1);

    assert_eq!(skills[0].version, "0.1.0");
    assert!(skills[0].author.is_none());
    assert!(skills[0].tags.is_empty());
    assert!(skills[0].tools.is_empty());
}

#[test]
fn toml_skill_invalid_syntax_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let skills_dir = dir.path().join("skills");
    let skill_dir = skills_dir.join("broken");
    fs::create_dir_all(&skill_dir).unwrap();

    fs::write(skill_dir.join("SKILL.toml"), "this is not valid toml {{{{").unwrap();

    let skills = load_skills(dir.path());

    assert!(skills.is_empty());
}

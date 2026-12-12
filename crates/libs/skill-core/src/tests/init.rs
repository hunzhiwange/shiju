use super::*;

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
fn skills_dir_path() {
    let base = std::path::Path::new("/home/user/.shiju-harness");

    let dir = skills_dir(base);

    assert_eq!(dir, PathBuf::from("/home/user/.shiju-harness/skills"));
}

use std::path::PathBuf;

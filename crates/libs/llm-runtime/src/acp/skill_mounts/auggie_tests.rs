use super::*;
use crate::acp::{host::SkillLease, skill_mounts::MountedSkills};

#[test]
fn acp_skill_coexistence_auggie_keeps_empty_selection_empty() {
    assert_eq!(selection(None::<&MountedSkills>).unwrap(), (String::new(), Vec::new()));
    assert_eq!(
        super::super::validate("auggie", true).is_ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64"))
            || (cfg!(target_os = "linux")
                && acp_agent_registry::reviewed_agent_command("auggie").unwrap().is_some())
    );
}

#[test]
fn acp_skill_coexistence_auggie_projects_only_selected_roots() {
    let workspace = tempfile::tempdir().unwrap();
    for name in ["native", "selected", "unselected"] {
        let path = workspace.path().join(name);
        fs::create_dir(&path).unwrap();
        fs::write(
            path.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: fixture\n---\nFixture body"),
        )
        .unwrap();
    }
    let selected = workspace.path().join("selected");
    let view = MountedSkills::prepare(
        &[acp_types::SessionSkillMount {
            name: "selected".into(),
            path: selected.to_string_lossy().into_owned(),
        }],
        workspace.path(),
        "auggie-test",
        &Default::default(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let (root, paths) = selection(Some(&view)).unwrap();
    assert_eq!(PathBuf::from(root), view.root().canonicalize().unwrap());
    assert_eq!(paths, [view.root().canonicalize().unwrap(), selected.canonicalize().unwrap()]);
    assert!(workspace.path().join("native/SKILL.md").is_file());
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_auggie_empty_skill_snapshot_stays_empty_and_cannot_be_reused() {
    let stage = tempfile::tempdir().unwrap();
    assert!(prepare_linux_skills(None::<&MountedSkills>, stage.path()).unwrap().is_empty());
    assert!(fs::read_dir(stage.path().join("skills")).unwrap().next().is_none());
    assert!(prepare_linux_skills(None::<&MountedSkills>, stage.path()).is_err());
}

#[test]
fn acp_linux_auggie_restricted_mode_never_expands_a_read_grant() {
    use acp_types::PermissionMode;
    use vw_api_acp_model::acp_model_source::AcpModelSource as Source;
    for source in [Source::CliLocal, Source::SessionModel] {
        for mode in [None, Some(PermissionMode::DenyAll), Some(PermissionMode::ApproveReads)] {
            assert!(!restricted_launch(source, mode, true, false));
            assert!(!restricted_launch(source, mode, false, true));
            let expected = source == Source::SessionModel
                && mode == Some(PermissionMode::ApproveReads)
                && cfg!(any(
                    all(target_os = "macos", target_arch = "aarch64"),
                    all(
                        target_os = "linux",
                        target_env = "gnu",
                        any(target_arch = "x86_64", target_arch = "aarch64")
                    )
                ));
            assert_eq!(restricted_launch(source, mode, false, false), expected);
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_auggie_skill_snapshot_materializes_only_the_current_selection() {
    let source = tempfile::tempdir().unwrap();
    for name in ["selected", "unselected"] {
        fs::create_dir(source.path().join(name)).unwrap();
        fs::write(
            source.path().join(name).join("SKILL.md"),
            format!("---\nname: {name}\ndescription: fixture\n---\nFixture body"),
        )
        .unwrap();
    }
    let selected = source.path().join("selected");
    let view = MountedSkills::prepare(
        &[acp_types::SessionSkillMount {
            name: "selected".into(),
            path: selected.to_string_lossy().into_owned(),
        }],
        source.path(),
        "auggie-linux-snapshot",
        &Default::default(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let stage = tempfile::tempdir().unwrap();
    let roots = prepare_linux_skills(Some(&view), stage.path()).unwrap();
    assert_eq!(roots, [stage.path().join("skills")]);
    assert!(roots[0].join("selected").symlink_metadata().unwrap().is_dir());
    assert_eq!(
        fs::read(roots[0].join("selected/SKILL.md")).unwrap(),
        fs::read(selected.join("SKILL.md")).unwrap()
    );
    assert!(!roots[0].join("unselected").exists());
    fs::write(selected.join("SKILL.md"), "changed after review").unwrap();
    let rejected = tempfile::tempdir().unwrap();
    assert!(prepare_linux_skills(Some(&view), rejected.path()).is_err());
    assert!(!rejected.path().join("skills").exists());
}

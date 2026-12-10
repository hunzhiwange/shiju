#[cfg(any(unix, windows))]
mod supported {
    use super::super::session_mounts::*;
    use std::{fs, path::Path};
    use acp_types::SessionSkillMount;
    use config_skills::SkillSecurityConfig;

    fn binding(project: &Path, session: &str) -> SessionSkillBinding {
        SessionSkillBinding {
            tenant: "tenant".into(),
            project: project.into(),
            session: session.into(),
            revision: 1,
        }
    }
    fn skill(root: &Path, name: &str) -> SessionSkillMount {
        let path = root.join(name);
        fs::create_dir_all(path.join("references")).unwrap();
        fs::create_dir_all(path.join("scripts")).unwrap();
        fs::write(
            path.join("SKILL.md"),
            "---\nname: demo\ndescription: example\n---\nRead references/info.txt\n",
        )
        .unwrap();
        fs::write(path.join("references/info.txt"), "first").unwrap();
        fs::write(path.join("scripts/run.sh"), "echo example\n").unwrap();
        SessionSkillMount { name: name.into(), path: path.to_str().unwrap().into() }
    }
    fn prepare(
        project: &Path,
        session: &str,
        mounts: &[SessionSkillMount],
    ) -> anyhow::Result<SessionSkillView> {
        SessionSkillView::prepare(
            binding(project, session),
            mounts,
            &SkillSecurityConfig::default(),
        )
    }
    #[test]
    fn session_skill_mount_view_isolates_and_revokes_without_deleting_source() {
        let temp = tempfile::tempdir().unwrap();
        let mount = skill(temp.path(), "demo");
        let first = prepare(temp.path(), "one", std::slice::from_ref(&mount)).unwrap();
        let second = prepare(temp.path(), "two", std::slice::from_ref(&mount)).unwrap();
        assert_ne!(first.root(), second.root());
        assert!(!first.root().starts_with(temp.path()));
        assert_eq!(
            fs::read_to_string(first.root().join("demo/references/info.txt")).unwrap(),
            "first"
        );
        assert!(first.root().join("demo/scripts/run.sh").is_file());
        let root = first.root().to_owned();
        drop(first);
        assert!(!root.exists());
        assert!(Path::new(&mount.path).join("SKILL.md").exists());
        second.validate().unwrap();
    }
    #[test]
    fn session_skill_mount_view_tracks_content_and_exact_replacement_atomically() {
        let temp = tempfile::tempdir().unwrap();
        let a = skill(temp.path(), "alpha");
        let b = skill(temp.path(), "beta");
        let old = prepare(temp.path(), "one", std::slice::from_ref(&a)).unwrap();
        fs::write(Path::new(&a.path).join("references/info.txt"), "other").unwrap();
        assert!(old.validate().is_err());
        let changed = prepare(temp.path(), "one", std::slice::from_ref(&a)).unwrap();
        assert_ne!(old.fingerprint(), changed.fingerprint());
        let both = prepare(temp.path(), "one", &[a.clone(), b.clone()]).unwrap();
        assert!(both.root().join("alpha").exists());
        let reduced = prepare(temp.path(), "one", std::slice::from_ref(&b)).unwrap();
        assert!(!reduced.root().join("alpha").exists());
        fs::remove_dir_all(&a.path).unwrap();
        assert!(prepare(temp.path(), "one", &[b, a]).is_err());
        reduced.validate().unwrap();
        assert!(
            prepare(temp.path(), "one", &[]).unwrap().root().read_dir().unwrap().next().is_none()
        );
    }
    #[test]
    fn session_skill_mount_view_rejects_duplicate_malicious_disabled_and_missing_sources() {
        let temp = tempfile::tempdir().unwrap();
        let mount = skill(temp.path(), "demo");
        assert!(prepare(temp.path(), "one", &[mount.clone(), mount.clone()]).is_err());
        for name in ["../escape", ".", "bad/name", "bad\\name", ""] {
            let mut invalid = mount.clone();
            invalid.name = name.into();
            assert!(prepare(temp.path(), "one", &[invalid]).is_err());
        }
        fs::write(Path::new(&mount.path).join("SKILL.disabled"), "").unwrap();
        assert!(prepare(temp.path(), "one", std::slice::from_ref(&mount)).is_err());
        fs::remove_file(Path::new(&mount.path).join("SKILL.disabled")).unwrap();
        fs::remove_file(Path::new(&mount.path).join("SKILL.md")).unwrap();
        fs::write(Path::new(&mount.path).join("SKILL.toml"), "name = 'demo'").unwrap();
        assert!(prepare(temp.path(), "one", std::slice::from_ref(&mount)).is_err());
        fs::remove_dir_all(&mount.path).unwrap();
        assert!(prepare(temp.path(), "one", &[mount]).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn session_skill_mount_view_rejects_links_and_source_identity_replacement() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let mount = skill(temp.path(), "demo");
        let view = prepare(temp.path(), "one", std::slice::from_ref(&mount)).unwrap();
        fs::rename(&mount.path, temp.path().join("moved")).unwrap();
        symlink(temp.path().join("moved"), &mount.path).unwrap();
        assert!(view.validate().is_err());
        assert!(prepare(temp.path(), "one", std::slice::from_ref(&mount)).is_err());
        fs::remove_file(&mount.path).unwrap();
        fs::rename(temp.path().join("moved"), &mount.path).unwrap();
        symlink(temp.path().join("outside"), Path::new(&mount.path).join("references/escape"))
            .unwrap();
        assert!(prepare(temp.path(), "one", &[mount]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn session_skill_mount_view_link_failure_preserves_previous_lease() {
        let temp = tempfile::tempdir().unwrap();
        let mount = skill(temp.path(), "demo");
        let old = prepare(temp.path(), "one", std::slice::from_ref(&mount)).unwrap();
        let mut oversized = mount.clone();
        oversized.name = "x".repeat(300); // Real filesystem ENAMETOOLONG when creating the link.
        assert!(prepare(temp.path(), "one", &[mount.clone(), oversized]).is_err());
        old.validate().unwrap();
        assert_eq!(old.root().read_dir().unwrap().count(), 1);
        let original = Path::new(&mount.path);
        fs::rename(original, temp.path().join("previous")).unwrap();
        skill(temp.path(), "demo");
        assert!(old.validate().is_err());
    }

    #[test]
    fn session_skill_mount_view_revision_and_tenant_bind_the_view() {
        let temp = tempfile::tempdir().unwrap();
        let mount = skill(temp.path(), "demo");
        let first = prepare(temp.path(), "one", std::slice::from_ref(&mount)).unwrap();
        let mut revised = binding(temp.path(), "one");
        revised.revision = 2;
        let second = SessionSkillView::prepare(
            revised.clone(),
            std::slice::from_ref(&mount),
            &SkillSecurityConfig::default(),
        )
        .unwrap();
        assert_ne!(first.fingerprint(), second.fingerprint());
        revised.tenant = "other".into();
        let third =
            SessionSkillView::prepare(revised, &[mount], &SkillSecurityConfig::default()).unwrap();
        assert_ne!(second.fingerprint(), third.fingerprint());
        assert_eq!(third.binding().tenant, "other");
    }

    #[test]
    fn session_skill_mount_view_reuses_security_audit() {
        let temp = tempfile::tempdir().unwrap();
        let mount = skill(temp.path(), "demo");
        let security = SkillSecurityConfig { reject_script_files: true, ..Default::default() };
        assert!(
            SessionSkillView::prepare(binding(temp.path(), "one"), &[mount], &security).is_err()
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_acp_skill_projection_is_read_only_and_replaces_the_exact_selection() {
        use config_runtime_paths::windows_private_dir::create_or_verify;

        let temp = tempfile::tempdir().unwrap();
        let workspace = temp.path().join("项目 工作区");
        create_or_verify(&workspace).unwrap();
        let first = skill(&workspace, "first");
        let second = skill(&workspace, "second");
        let initial = prepare(&workspace, "one", &[first.clone(), second.clone()]).unwrap();
        let private = initial.root().parent().unwrap();
        create_or_verify(private).unwrap();
        let projected = initial.root().join("first/references/info.txt");
        assert_eq!(fs::read_to_string(&projected).unwrap(), "first");
        assert!(fs::OpenOptions::new().write(true).open(&projected).is_err());
        assert!(fs::remove_file(&projected).is_err());
        initial.validate().unwrap();

        let revised = prepare(&workspace, "one", std::slice::from_ref(&second)).unwrap();
        assert_ne!(initial.fingerprint(), revised.fingerprint());
        assert!(!revised.root().join("first").exists());
        let previous = initial.root().to_owned();
        let source_path = Path::new(&first.path).join("references/info.txt");
        let sources = crate::session_sources::SessionSkillSources::new(
            initial, vec![first.clone(), second],
        );
        assert!(sources.allows_read(&projected));
        assert!(!sources.allows_read(&source_path));
        sources.revoke();
        assert!(!sources.allows_read(&projected));
        drop(sources);
        assert!(!previous.exists());
        assert!(Path::new(&first.path).join("SKILL.md").exists());
        revised.validate().unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn windows_acp_skill_snapshot_copies_only_the_verified_selection() {
        let temp = tempfile::tempdir().unwrap();
        let selected = skill(temp.path(), "selected");
        skill(temp.path(), "unselected");
        let view = prepare(temp.path(), "one", std::slice::from_ref(&selected)).unwrap();
        let destination = temp.path().join("launch").join("skills");
        config_runtime_paths::windows_private_dir::create_or_verify(destination.parent().unwrap())
            .unwrap();
        view.snapshot(&destination).unwrap();
        assert_eq!(
            fs::read_to_string(destination.join("selected/references/info.txt")).unwrap(),
            "first"
        );
        assert!(!destination.join("unselected").exists());
        assert!(view.snapshot(&destination).is_err());

        fs::write(Path::new(&selected.path).join("references/info.txt"), "changed").unwrap();
        let rejected = destination.with_file_name("changed");
        assert!(view.snapshot(&rejected).is_err());
        assert!(!rejected.exists());
    }

    #[cfg(windows)]
    #[test]
    fn windows_acp_skill_rejects_parent_replacement_with_the_original_source() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join("original");
        let mount = skill(&parent, "demo");
        let prior = prepare(temp.path(), "one", std::slice::from_ref(&mount)).unwrap();
        let moved = temp.path().join("moved");
        fs::rename(&parent, &moved).unwrap();
        fs::create_dir(&parent).unwrap();
        fs::rename(moved.join("demo"), &mount.path).unwrap();

        assert!(prior.validate().is_err());
        let current = prepare(temp.path(), "one", &[mount]).unwrap();
        assert_ne!(prior.fingerprint(), current.fingerprint());
    }

    #[cfg(windows)]
    #[test]
    fn windows_acp_skill_same_name_keeps_the_workspace_choice_and_rejects_explicit_conflict() {
        use crate::{catalog, session_sources::SessionSkillSources};

        let temp = tempfile::tempdir().unwrap();
        let child = temp.path().join("项目 工作区");
        let parent_skills = crate::local_sources::workspace_skills_dir(temp.path());
        let child_skills = crate::local_sources::workspace_skills_dir(&child);
        let inherited = skill(&parent_skills, "demo");
        let local = skill(&child_skills, "demo");
        let selected = catalog::load_project_skills_with_config(&child, &Default::default());
        assert_eq!(
            selected.iter().filter(|skill| skill.invocation_name() == "demo").count(),
            1
        );
        let local_path = Path::new(&local.path).join("SKILL.md").canonicalize().unwrap();
        assert!(selected.iter().any(|skill| {
            skill.invocation_name() == "demo"
                && skill.location.as_ref().is_some_and(|location| {
                    location.canonicalize().is_ok_and(|path| path == local_path)
                })
        }));
        let view = prepare(&child, "one", std::slice::from_ref(&inherited)).unwrap();
        let sources = SessionSkillSources::new(view, vec![inherited]);
        assert!(sources.extend(selected, &Default::default(), false).is_err());
    }
}

#[cfg(not(any(unix, windows)))]
#[test]
fn session_skill_mount_view_reports_unsupported_platform() {
    use super::session_mounts::{SessionSkillBinding, SessionSkillView};
    let temp = tempfile::tempdir().unwrap();
    let mount = acp_types::SessionSkillMount {
        name: "demo".into(),
        path: temp.path().to_str().unwrap().into(),
    };
    let binding = SessionSkillBinding {
        tenant: "tenant".into(),
        project: temp.path().into(),
        session: "session".into(),
        revision: 1,
    };
    let result = SessionSkillView::prepare(binding, &[mount], &Default::default());
    assert!(result.err().unwrap().to_string().contains("unsupported"));
}

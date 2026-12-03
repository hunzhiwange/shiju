use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

fn private(path: &Path) {
    fs::create_dir(path).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

fn roots() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let base = directory.path().canonicalize().unwrap();
    let history = base.join("persistent");
    let staged = base.join("staged");
    private(&history);
    private(&staged);
    (directory, history, staged)
}

#[test]
fn acp_linux_auggie_workspace_snapshot_excludes_host_settings_and_only_keeps_native_skills() {
    let directory = tempfile::tempdir().unwrap();
    let base = directory.path().canonicalize().unwrap();
    let workspace = base.join("workspace");
    private(&workspace);
    fs::write(workspace.join("source.rs"), "source").unwrap();
    for name in [".git", ".shiju", ".ssh", ".codex", ".agents", ".skills"] {
        fs::create_dir(workspace.join(name)).unwrap();
        fs::write(workspace.join(name).join("secret"), "hidden").unwrap();
    }
    for name in [".env", ".env.local", ".vwacprc.json", ".mcp.json"] {
        fs::write(workspace.join(name), "hidden").unwrap();
    }
    fs::create_dir_all(workspace.join(".augment/skills/native")).unwrap();
    fs::write(workspace.join(".augment/settings.json"), "hidden").unwrap();
    fs::write(workspace.join(".augment/skills/native/SKILL.md"), "native skill").unwrap();
    let snapshot = base.join("snapshot");
    snapshot_workspace(&workspace, &snapshot).unwrap();
    assert_eq!(fs::read_to_string(snapshot.join("source.rs")).unwrap(), "source");
    assert_eq!(
        fs::read_to_string(snapshot.join(".augment/skills/native/SKILL.md")).unwrap(),
        "native skill"
    );
    for name in [
        ".git",
        ".shiju",
        ".ssh",
        ".codex",
        ".agents",
        ".skills",
        ".env",
        ".env.local",
        ".vwacprc.json",
        ".mcp.json",
        ".augment/settings.json",
    ] {
        assert!(!snapshot.join(name).exists(), "copied {name}");
    }
    fs::write(snapshot.join("source.rs"), "changed only in request").unwrap();
    assert_eq!(fs::read_to_string(workspace.join("source.rs")).unwrap(), "source");
}

#[test]
fn acp_linux_auggie_workspace_snapshot_rejects_links_special_files_and_oversize_content() {
    for kind in ["symlink", "hardlink", "fifo", "large"] {
        let directory = tempfile::tempdir().unwrap();
        let base = directory.path().canonicalize().unwrap();
        let source = base.join("source");
        private(&source);
        let outside = base.join("outside");
        fs::write(&outside, "must not import").unwrap();
        let path = source.join("item");
        match kind {
            "symlink" => symlink(&outside, &path).unwrap(),
            "hardlink" => fs::hard_link(&outside, &path).unwrap(),
            "fifo" => {
                let path = CString::new(path.as_os_str().as_bytes()).unwrap();
                assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
            }
            "large" => File::create(path).unwrap().set_len(BYTE_LIMIT + 1).unwrap(),
            _ => unreachable!(),
        }
        assert!(snapshot_workspace(&source, &base.join("snapshot")).is_err(), "accepted {kind}");
        assert_eq!(fs::read_to_string(outside).unwrap(), "must not import");
    }
}

#[test]
fn acp_linux_auggie_snapshot_budget_is_shared_across_nested_directories() {
    let directory = tempfile::tempdir().unwrap();
    let base = directory.path().canonicalize().unwrap();
    let source = base.join("source");
    private(&source);
    fs::create_dir(source.join("nested")).unwrap();
    fs::write(source.join("first"), "123").unwrap();
    fs::write(source.join("nested/second"), "456").unwrap();
    for (suffix, budget) in [
        ("bytes", Budget { bytes: 5, entries: 10 }),
        ("entries", Budget { bytes: 100, entries: 2 }),
    ] {
        let destination = base.join(suffix);
        private(&destination);
        let mut budget = budget;
        assert!(
            copy_directory(
                &open_directory(&source).unwrap(),
                &open_directory(&destination).unwrap(),
                &mut budget,
                0,
                true,
                false
            )
            .is_err()
        );
    }
}

#[test]
fn acp_linux_auggie_history_blocks_concurrent_lease_and_unclean_stop() {
    let (_directory, root, staged) = roots();
    let mut lease = HistoryLease::restore(root.clone(), staged.clone()).unwrap();
    assert!(root.join("DIRTY").is_file());
    assert!(HistoryLease::restore(root.clone(), staged.clone()).is_err());
    lease.started();
    drop(lease);
    assert!(root.join("DIRTY").is_file());
    assert!(HistoryLease::restore(root, staged).is_err());
}

#[test]
fn acp_linux_auggie_spawn_failure_clears_dirty_without_publishing_history() {
    let (_directory, root, staged) = roots();
    let lease = HistoryLease::restore(root.clone(), staged.clone()).unwrap();
    fs::write(staged.join("not-started"), "do not persist").unwrap();
    drop(lease);
    assert!(!root.join("DIRTY").exists());
    assert!(!root.join("checkpoint").exists());
}

#[test]
fn acp_linux_auggie_confirmed_reap_atomically_checkpoints_and_restores_private_history() {
    let (_directory, root, staged) = roots();
    let mut lease = HistoryLease::restore(root.clone(), staged.clone()).unwrap();
    lease.started();
    fs::write(staged.join("session.json"), "first turn").unwrap();
    lease.reaped();
    assert!(!root.join("DIRTY").exists());
    assert_eq!(fs::metadata(root.join("checkpoint")).unwrap().permissions().mode() & 0o7777, 0o700);
    assert_eq!(fs::read_to_string(root.join("checkpoint/session.json")).unwrap(), "first turn");
    drop(lease);
    fs::remove_file(staged.join("session.json")).unwrap();
    let mut next = HistoryLease::restore(root.clone(), staged.clone()).unwrap();
    assert_eq!(fs::read_to_string(staged.join("session.json")).unwrap(), "first turn");
    next.started();
    fs::write(staged.join("session.json"), "second turn").unwrap();
    next.reaped();
    assert!(!root.join("DIRTY").exists());
    assert_eq!(fs::read_to_string(root.join("checkpoint/session.json")).unwrap(), "second turn");
}

#[test]
fn acp_linux_auggie_checkpoint_is_private_under_permissive_umask() {
    const CHILD: &str = "SHIJU_AUGGIE_CHECKPOINT_UMASK_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "auggie_linux_io::tests::acp_linux_auggie_checkpoint_is_private_under_permissive_umask",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{stdout} {}", String::from_utf8_lossy(&output.stderr));
        assert!(stdout.contains("running 1 test"), "child test filter matched no test: {stdout}");
        return;
    }
    // This process runs only this test; the parent's parallel tests keep their umask.
    unsafe { libc::umask(0) };
    let (_directory, root, staged) = roots();
    let mut lease = HistoryLease::restore(root.clone(), staged.clone()).unwrap();
    lease.started();
    fs::write(staged.join("session"), "clean previous turn").unwrap();
    lease.reaped();
    assert!(!root.join("DIRTY").exists());
    assert_eq!(fs::metadata(root.join("checkpoint")).unwrap().permissions().mode() & 0o7777, 0o700);
    drop(lease);
    fs::remove_file(staged.join("session")).unwrap();
    let restored = HistoryLease::restore(root, staged.clone()).unwrap();
    assert_eq!(fs::read_to_string(staged.join("session")).unwrap(), "clean previous turn");
    drop(restored);
}

#[test]
fn acp_linux_auggie_history_link_or_root_replacement_never_updates_checkpoint() {
    for replace in [false, true] {
        let (_directory, root, staged) = roots();
        private(&root.join("checkpoint"));
        fs::write(root.join("checkpoint/session"), "previous clean turn").unwrap();
        let mut lease = HistoryLease::restore(root.clone(), staged.clone()).unwrap();
        lease.started();
        if replace {
            fs::rename(&staged, staged.with_extension("old")).unwrap();
            private(&staged);
            fs::write(staged.join("session"), "replaced directory").unwrap();
        } else {
            fs::remove_file(staged.join("session")).unwrap();
            symlink(root.join("checkpoint/session"), staged.join("session")).unwrap();
        }
        lease.reaped();
        assert!(root.join("DIRTY").exists());
        assert_eq!(
            fs::read_to_string(root.join("checkpoint/session")).unwrap(),
            "previous clean turn"
        );
    }
}

#[test]
fn acp_linux_auggie_history_refuses_unowned_permissions_and_checkpoint_links() {
    let (_directory, root, staged) = roots();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(HistoryLease::restore(root.clone(), staged.clone()).is_err());
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    symlink(&staged, root.join("checkpoint")).unwrap();
    assert!(HistoryLease::restore(root.clone(), staged).is_err());
    assert!(!root.join("DIRTY").exists());
}

use super::*;
use model_transport::RelayIdentity;
use std::sync::atomic::{AtomicBool, Ordering};
use vw_api_transport::TenantScope;

fn make_view(workspace: &Path, scope: &str, tenant: &TenantScope) -> MountedSkills {
    let selected = workspace.join("chosen");
    fs::create_dir(&selected).unwrap();
    fs::write(selected.join("SKILL.md"), "---\nname: chosen\ndescription: fixture\n---\nRead the attachment.").unwrap();
    fs::write(selected.join("value.txt"), "selected attachment").unwrap();
    fs::write(workspace.join("unselected.txt"), "outside the snapshot").unwrap();
    MountedSkills::prepare(
        &[acp_types::SessionSkillMount {
            name: "chosen".into(),
            path: selected.to_str().unwrap().into(),
        }],
        workspace, scope, &Default::default(), tenant,
    ).unwrap().unwrap()
}

fn launch(tenant: TenantScope, scope: &str) -> Arc<RelayBinding> {
    RelayBinding::new(RelayIdentity {
        tenant,
        project: "workspace".into(),
        session: format!("{scope}:sigit"),
        provider: "fixture".into(),
        model: "fixture".into(),
        generation: 0,
    }, std::time::Duration::from_secs(30)).unwrap()
}

#[test]
fn sigit_reviewed_snapshot_only_maps_selected_paths_for_its_live_launch() {
    let workspace = tempfile::tempdir().unwrap();
    let alternate = tempfile::tempdir().unwrap();
    let tenant = TenantScope::default();
    let scope = "session:acp-source-0:fixture";
    let binding = launch(tenant.clone(), scope);
    let view = make_view(workspace.path(), scope, &tenant);
    assert!(view.snapshot_for_reviewed_launch(binding.clone(), workspace.path()).is_err());

    let current = Arc::new(AtomicBool::new(true));
    let keep_current = current.clone();
    let view = view.with_current(move || keep_current.load(Ordering::SeqCst));
    for wrong in [
        launch(tenant.clone(), "other-session:acp-source-0:fixture"),
        launch(tenant.clone(), "session:acp-source-1:fixture"),
        launch(TenantScope::new("foreign-platform", "foreign-company").unwrap(), scope),
    ] {
        assert!(view.snapshot_for_reviewed_launch(wrong, workspace.path()).is_err());
    }
    assert!(view.snapshot_for_reviewed_launch(binding.clone(), alternate.path()).is_err());

    let snapshot = view.snapshot_for_reviewed_launch(binding, workspace.path()).unwrap();
    let root = snapshot.mount_source().unwrap();
    assert_eq!(snapshot.selected_sandbox_directories().unwrap(), [PathBuf::from("/run/shiju/skills/chosen")]);
    assert!(root.join("chosen/SKILL.md").is_file());
    assert_eq!(fs::read_to_string(root.join("chosen/value.txt")).unwrap(), "selected attachment");
    assert!(!root.join("unselected.txt").exists());
    let attachment = Path::new("/run/shiju/skills/chosen/value.txt");
    let (held, relative) = snapshot.resolve_read(attachment).unwrap();
    assert!(held.metadata().unwrap().is_dir());
    assert_eq!(relative, Path::new("chosen/value.txt"));
    for path in [
        workspace.path().join("chosen/value.txt"),
        PathBuf::from("/run/shiju/skills-other/chosen/value.txt"),
        PathBuf::from("/run/shiju/skills/chosen/../unselected.txt"),
        PathBuf::from("/run/shiju/skills/unselected/value.txt"),
        PathBuf::from("/run/shiju/skills/chosen"),
    ] {
        assert!(snapshot.resolve_read(&path).is_err());
    }
    current.store(false, Ordering::SeqCst);
    assert!(snapshot.resolve_read(attachment).is_err());
    assert!(snapshot.mount_source().is_err());
}

#[test]
fn sigit_reviewed_snapshot_rejects_replaced_root_and_revoked_launch() {
    let workspace = tempfile::tempdir().unwrap();
    let tenant = TenantScope::default();
    let scope = "session:acp-source-0:fixture";
    let binding = launch(tenant.clone(), scope);
    let view = make_view(workspace.path(), scope, &tenant).with_current(|| true);
    let first = view.snapshot_for_reviewed_launch(binding.clone(), workspace.path()).unwrap();
    let root = first.mount_source().unwrap().to_owned();
    fs::rename(&root, root.with_file_name("moved")).unwrap();
    fs::create_dir(&root).unwrap();
    assert!(first.resolve_read(Path::new("/run/shiju/skills/chosen/SKILL.md")).is_err());

    let second = view.snapshot_for_reviewed_launch(binding.clone(), workspace.path()).unwrap();
    binding.revoke();
    assert!(second.selected_sandbox_directories().is_err());
}

use std::{fs, path::PathBuf, sync::Arc};

use uuid::Uuid;
use vw_api_transport::{ProjectScope, TenantScope};

use super::{
    super::{
        super::recovery_store::{
            AttemptOwner, NativeSessionRef, RecoveryLaunch, RecoveryRequest, RecoveryState,
            RecoveryStore, RecoveryTarget,
        },
        codex_resume::{Confirmation, process_identity},
    },
    Binding, Capture, locked_kimi_session_id,
};

struct KimiFixture {
    _root: tempfile::TempDir,
    workspace: PathBuf,
    other_workspace: PathBuf,
    kimi_root: PathBuf,
    scope: ProjectScope,
    store: Arc<RecoveryStore>,
    owner: AttemptOwner,
}

impl KimiFixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let workspace = base.join("workspace");
        let other_workspace = base.join("other-workspace");
        let kimi_root = base.join(".kimi");
        fs::create_dir_all(&workspace).unwrap();
        fs::create_dir_all(&other_workspace).unwrap();
        fs::create_dir_all(kimi_root.join("locks/sessions")).unwrap();
        fs::create_dir_all(kimi_root.join("sessions")).unwrap();

        let tenant = TenantScope::new("kimi-resume-fixture", Uuid::new_v4().to_string()).unwrap();
        let scope = ProjectScope::new(tenant, "project".into()).unwrap();
        let store = Arc::new(RecoveryStore::open(&base).unwrap());
        let owner = AttemptOwner {
            boot_id: Uuid::new_v4(),
            gateway: process_identity(std::process::id()).unwrap(),
        };
        Self { _root: root, workspace, other_workspace, kimi_root, scope, store, owner }
    }

    fn write_session(&self, id: &str, workspace: &std::path::Path) {
        let dir = self.kimi_root.join("sessions/ws-hash").join(id);
        fs::create_dir_all(dir.join("agents/main")).unwrap();
        fs::write(
            dir.join("state.json"),
            serde_json::json!({
                "cwd": workspace.to_str().unwrap(),
                "title": "Fix terminal disconnect",
                "createdAt": "2026-12-24T14:13:23Z",
                "updatedAt": "2026-12-24T14:15:00Z",
            })
            .to_string(),
        )
        .unwrap();
        fs::write(dir.join("agents/main/wire.jsonl"), "{\"type\":\"turn.started\"}\n").unwrap();
    }

    fn write_lock(&self, id: &str, pid: u32) -> PathBuf {
        let path = self.kimi_root.join("locks/sessions").join(format!("{id}.lock"));
        fs::write(
            &path,
            serde_json::json!({
                "version": 1,
                "token": format!("{pid}:{}", Uuid::new_v4()),
                "pid": pid,
            })
            .to_string(),
        )
        .unwrap();
        path
    }
}

#[test]
fn workbench_recovery_kimi_detects_single_owned_session_lock() {
    let fixture = KimiFixture::new();
    let child = process_identity(std::process::id()).unwrap();
    assert_eq!(locked_kimi_session_id(child, &fixture.kimi_root), None);

    let _foreign = fixture.write_lock("foreign-session", u32::MAX);
    assert_eq!(locked_kimi_session_id(child, &fixture.kimi_root), None);

    let first_lock = fixture.write_lock("kimi-ses-1", std::process::id());
    assert_eq!(locked_kimi_session_id(child, &fixture.kimi_root).as_deref(), Some("kimi-ses-1"));

    let second_lock = fixture.write_lock("kimi-ses-2", std::process::id());
    assert_eq!(locked_kimi_session_id(child, &fixture.kimi_root), None);

    fs::remove_file(first_lock).unwrap();
    assert_eq!(locked_kimi_session_id(child, &fixture.kimi_root).as_deref(), Some("kimi-ses-2"));
    fs::remove_file(second_lock).unwrap();
    assert_eq!(locked_kimi_session_id(child, &fixture.kimi_root), None);
}

#[test]
fn workbench_recovery_kimi_captures_active_session_and_confirms_reopen() {
    let fixture = KimiFixture::new();
    let session_id = "ses-kimi-1";
    let child = process_identity(std::process::id()).unwrap();
    let record = fixture
        .store
        .create(
            &fixture.scope,
            session_id,
            RecoveryLaunch {
                host_id: "local-host".into(),
                directory: fixture.workspace.to_str().unwrap().to_owned(),
                target: RecoveryTarget::NativeCli { app_id: "kimi".into() },
            },
            true,
            fixture.owner,
        )
        .unwrap();
    let gen1 = record.attempt.unwrap().generation;
    fixture.store.record_process(&fixture.scope, session_id, gen1, child).unwrap();
    fixture
        .store
        .confirm_unreferenced_native_start(&fixture.scope, session_id, gen1, child)
        .unwrap();

    let mut capture = Capture::new(Binding {
        scope: fixture.scope.clone(),
        session_id: session_id.into(),
        generation: gen1,
        store: fixture.store.clone(),
        directory: fixture.workspace.clone(),
        history_root: fixture.kimi_root.clone(),
        installation_id: "kimi-install".into(),
        expected: None,
        child,
    });
    assert_eq!(capture.status(), Confirmation::Confirmed);

    let kimi_id = "kimi_conv_01";
    let _lock = fixture.write_lock(kimi_id, std::process::id());
    // Before wire.jsonl exists on disk, poll waits quietly without failing.
    capture.poll();
    assert!(fixture.store.get(&fixture.scope, session_id).unwrap().reference.is_none());

    fixture.write_session(kimi_id, &fixture.workspace);
    capture.poll();

    let updated = fixture.store.get(&fixture.scope, session_id).unwrap();
    assert_eq!(updated.state, RecoveryState::Running);
    assert_eq!(
        updated.reference,
        Some(NativeSessionRef::NativeCli {
            app_id: "kimi".into(),
            id: kimi_id.into(),
            installation_id: "kimi-install".into(),
        }),
    );

    // Simulate gateway restart and resume of the exact Kimi session ID.
    let ended = updated.attempt.unwrap();
    fixture.store.release_ended_attempt(&fixture.scope, session_id, "local-host", ended).unwrap();
    let claimed = fixture
        .store
        .claim(
            &fixture.scope,
            session_id,
            "local-host",
            RecoveryRequest::Automatic { round: Uuid::new_v4() },
            fixture.owner,
        )
        .unwrap();
    let gen2 = claimed.attempt.unwrap().generation;
    fixture.store.record_process(&fixture.scope, session_id, gen2, child).unwrap();

    let mut resume_capture = Capture::new(Binding {
        scope: fixture.scope.clone(),
        session_id: session_id.into(),
        generation: gen2,
        store: fixture.store.clone(),
        directory: fixture.workspace.clone(),
        history_root: fixture.kimi_root.clone(),
        installation_id: "kimi-install".into(),
        expected: Some(kimi_id.into()),
        child,
    });
    assert_eq!(resume_capture.status(), Confirmation::Starting);
    resume_capture.poll();
    assert_eq!(resume_capture.status(), Confirmation::Confirmed);
    let reopened = fixture.store.get(&fixture.scope, session_id).unwrap();
    assert_eq!(reopened.state, RecoveryState::Running);
    assert!(reopened.reopened);
}

#[test]
fn workbench_recovery_kimi_rejects_mismatched_workspace_and_wrong_session_on_resume() {
    let fixture = KimiFixture::new();
    let session_id = "ses-kimi-mismatch";
    let child = process_identity(std::process::id()).unwrap();
    let expected_id = "kimi_expected";
    let wrong_id = "kimi_wrong";
    fixture.write_session(expected_id, &fixture.other_workspace);
    fixture.write_session(wrong_id, &fixture.workspace);

    let record = fixture
        .store
        .create(
            &fixture.scope,
            session_id,
            RecoveryLaunch {
                host_id: "local-host".into(),
                directory: fixture.workspace.to_str().unwrap().to_owned(),
                target: RecoveryTarget::NativeCli { app_id: "kimi".into() },
            },
            true,
            fixture.owner,
        )
        .unwrap();
    let gen1 = record.attempt.unwrap().generation;
    fixture.store.record_process(&fixture.scope, session_id, gen1, child).unwrap();
    fixture
        .store
        .record_reference(
            &fixture.scope,
            session_id,
            gen1,
            NativeSessionRef::NativeCli {
                app_id: "kimi".into(),
                id: expected_id.into(),
                installation_id: "kimi-install".into(),
            },
        )
        .unwrap();

    // 1. Locking a different session ID than expected fails confirmation.
    let wrong_lock = fixture.write_lock(wrong_id, std::process::id());
    let mut wrong_capture = Capture::new(Binding {
        scope: fixture.scope.clone(),
        session_id: session_id.into(),
        generation: gen1,
        store: fixture.store.clone(),
        directory: fixture.workspace.clone(),
        history_root: fixture.kimi_root.clone(),
        installation_id: "kimi-install".into(),
        expected: Some(expected_id.into()),
        child,
    });
    wrong_capture.poll();
    assert_eq!(wrong_capture.status(), Confirmation::Unavailable);
    fs::remove_file(wrong_lock).unwrap();

    // 2. Locking expected_id whose state.json points to other_workspace fails confirmation.
    let mismatched_lock = fixture.write_lock(expected_id, std::process::id());
    let mut mismatch_capture = Capture::new(Binding {
        scope: fixture.scope.clone(),
        session_id: session_id.into(),
        generation: gen1,
        store: fixture.store.clone(),
        directory: fixture.workspace.clone(),
        history_root: fixture.kimi_root.clone(),
        installation_id: "kimi-install".into(),
        expected: Some(expected_id.into()),
        child,
    });
    mismatch_capture.poll();
    assert_eq!(mismatch_capture.status(), Confirmation::Unavailable);
    fs::remove_file(mismatched_lock).unwrap();
}

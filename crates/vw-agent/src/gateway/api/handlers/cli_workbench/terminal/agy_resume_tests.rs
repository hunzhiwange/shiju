use std::{fs, path::PathBuf, sync::Arc};

use rusqlite::{Connection, params};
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
    Binding, Capture, open_presence_conversation_id,
};

struct AgyFixture {
    _root: tempfile::TempDir,
    workspace: PathBuf,
    other_workspace: PathBuf,
    agy_root: PathBuf,
    scope: ProjectScope,
    store: Arc<RecoveryStore>,
    owner: AttemptOwner,
}

impl AgyFixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let workspace = base.join("workspace");
        let other_workspace = base.join("other-workspace");
        let agy_root = base.join(".gemini/antigravity-cli");
        fs::create_dir_all(&workspace).unwrap();
        fs::create_dir_all(&other_workspace).unwrap();
        fs::create_dir_all(agy_root.join("presence")).unwrap();
        fs::create_dir_all(agy_root.join("brain")).unwrap();

        let conn = Connection::open(agy_root.join("conversation_summaries.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE conversation_summaries (
                conversation_id TEXT PRIMARY KEY,
                title TEXT NOT NULL DEFAULT '',
                workspace_uris TEXT NOT NULL,
                preview TEXT NOT NULL DEFAULT '',
                last_modified_time TEXT NOT NULL
            );",
        )
        .unwrap();

        let tenant = TenantScope::new("agy-resume-fixture", Uuid::new_v4().to_string()).unwrap();
        let scope = ProjectScope::new(tenant, "project".into()).unwrap();
        let store = Arc::new(RecoveryStore::open(&base).unwrap());
        let owner = AttemptOwner {
            boot_id: Uuid::new_v4(),
            gateway: process_identity(std::process::id()).unwrap(),
        };
        Self { _root: root, workspace, other_workspace, agy_root, scope, store, owner }
    }

    fn insert_summary(&self, id: Uuid, workspace: &std::path::Path) {
        let uri = reqwest::Url::from_file_path(workspace).unwrap().to_string();
        let uris = serde_json::to_string(&vec![uri]).unwrap();
        let conn = Connection::open(self.agy_root.join("conversation_summaries.db")).unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO conversation_summaries
             (conversation_id, title, workspace_uris, preview, last_modified_time)
             VALUES (?1, 'Fix disconnect', ?2, 'preview', '2026-12-24 14:13:23.000000+00:00')",
            params![id.to_string(), uris],
        )
        .unwrap();
    }

    fn open_lock(&self, id: Uuid) -> fs::File {
        fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(self.agy_root.join("presence").join(format!("{id}.lock")))
            .unwrap()
    }
}

#[test]
fn workbench_recovery_agy_detects_single_open_presence_lock_via_proc_pidfdinfo() {
    let fixture = AgyFixture::new();
    let pid = std::process::id();
    assert_eq!(open_presence_conversation_id(pid, &fixture.agy_root), None);

    let first_id = Uuid::new_v4();
    let first_lock = fixture.open_lock(first_id);
    assert_eq!(open_presence_conversation_id(pid, &fixture.agy_root), Some(first_id));

    let second_id = Uuid::new_v4();
    let second_lock = fixture.open_lock(second_id);
    assert_eq!(open_presence_conversation_id(pid, &fixture.agy_root), None);

    drop(first_lock);
    assert_eq!(open_presence_conversation_id(pid, &fixture.agy_root), Some(second_id));
    drop(second_lock);
    assert_eq!(open_presence_conversation_id(pid, &fixture.agy_root), None);
}

#[test]
fn workbench_recovery_agy_captures_active_conversation_and_confirms_reopen() {
    let fixture = AgyFixture::new();
    let session_id = "ses-agy-1";
    let child = process_identity(std::process::id()).unwrap();
    let record = fixture
        .store
        .create(
            &fixture.scope,
            session_id,
            RecoveryLaunch {
                host_id: "local-host".into(),
                directory: fixture.workspace.to_str().unwrap().to_owned(),
                target: RecoveryTarget::NativeAgy,
            },
            true,
            fixture.owner,
        )
        .unwrap();
    let gen1 = record.attempt.unwrap().generation;
    fixture.store.record_process(&fixture.scope, session_id, gen1, child).unwrap();
    fixture.store.confirm_agy_unreferenced_start(&fixture.scope, session_id, gen1, child).unwrap();

    let mut capture = Capture::new(Binding {
        scope: fixture.scope.clone(),
        session_id: session_id.into(),
        generation: gen1,
        store: fixture.store.clone(),
        directory: fixture.workspace.clone(),
        history_root: fixture.agy_root.clone(),
        installation_id: "agy-install".into(),
        expected: None,
        child,
    });
    assert_eq!(capture.status(), Confirmation::Confirmed);

    let conv_id = Uuid::new_v4();
    fixture.insert_summary(conv_id, &fixture.workspace);
    let _lock = fixture.open_lock(conv_id);
    capture.poll();

    let updated = fixture.store.get(&fixture.scope, session_id).unwrap();
    assert_eq!(updated.state, RecoveryState::Running);
    assert_eq!(
        updated.reference,
        Some(NativeSessionRef::Agy { id: conv_id, installation_id: "agy-install".into() }),
    );

    // Simulate gateway restart and resume of the exact conversation ID.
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
        history_root: fixture.agy_root.clone(),
        installation_id: "agy-install".into(),
        expected: Some(conv_id),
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
fn workbench_recovery_agy_rejects_mismatched_workspace_and_wrong_conversation_on_resume() {
    let fixture = AgyFixture::new();
    let session_id = "ses-agy-mismatch";
    let child = process_identity(std::process::id()).unwrap();
    let expected_id = Uuid::new_v4();
    let wrong_id = Uuid::new_v4();
    fixture.insert_summary(expected_id, &fixture.other_workspace);
    fixture.insert_summary(wrong_id, &fixture.workspace);

    let record = fixture
        .store
        .create(
            &fixture.scope,
            session_id,
            RecoveryLaunch {
                host_id: "local-host".into(),
                directory: fixture.workspace.to_str().unwrap().to_owned(),
                target: RecoveryTarget::NativeAgy,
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
            NativeSessionRef::Agy { id: expected_id, installation_id: "agy-install".into() },
        )
        .unwrap();

    // 1. Opening a different conversation ID than expected fails confirmation.
    let wrong_lock = fixture.open_lock(wrong_id);
    let mut wrong_capture = Capture::new(Binding {
        scope: fixture.scope.clone(),
        session_id: session_id.into(),
        generation: gen1,
        store: fixture.store.clone(),
        directory: fixture.workspace.clone(),
        history_root: fixture.agy_root.clone(),
        installation_id: "agy-install".into(),
        expected: Some(expected_id),
        child,
    });
    wrong_capture.poll();
    assert_eq!(wrong_capture.status(), Confirmation::Unavailable);
    drop(wrong_lock);

    // 2. Opening expected_id whose summary points to other_workspace fails confirmation.
    let mismatched_lock = fixture.open_lock(expected_id);
    let mut mismatch_capture = Capture::new(Binding {
        scope: fixture.scope.clone(),
        session_id: session_id.into(),
        generation: gen1,
        store: fixture.store.clone(),
        directory: fixture.workspace.clone(),
        history_root: fixture.agy_root.clone(),
        installation_id: "agy-install".into(),
        expected: Some(expected_id),
        child,
    });
    mismatch_capture.poll();
    assert_eq!(mismatch_capture.status(), Confirmation::Unavailable);
    drop(mismatched_lock);
}

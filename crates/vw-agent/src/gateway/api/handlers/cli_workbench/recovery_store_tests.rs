use std::{sync::Barrier, thread};

use vw_api_transport::{TenantScope, id::UserId};

use super::*;

fn project(platform: &str, company: &str, user: &str, project: &str) -> ProjectScope {
    let tenant =
        TenantScope::new(platform, company).unwrap().with_user_id(UserId::new(user).unwrap());
    ProjectScope::new(tenant, project.into()).unwrap()
}

fn scope() -> ProjectScope {
    project("platform", "company", "alice", "project")
}

fn launch(directory: &Path) -> RecoveryLaunch {
    RecoveryLaunch {
        host_id: "host".into(),
        directory: directory.canonicalize().unwrap().into_os_string().into_string().unwrap(),
        target: RecoveryTarget::NativeCodex,
    }
}

fn process(pid: u32, started_at: u64) -> ProcessIdentity {
    ProcessIdentity {
        pid: NonZeroU32::new(pid).unwrap(),
        started_at: NonZeroU64::new(started_at).unwrap(),
    }
}

fn owner(boot: u128) -> AttemptOwner {
    AttemptOwner { boot_id: Uuid::from_u128(boot), gateway: process(10, 20) }
}

fn reference(installation_id: &str) -> NativeSessionRef {
    NativeSessionRef::Codex { id: Uuid::from_u128(1), installation_id: installation_id.into() }
}

fn seed(store: &RecoveryStore, scope: &ProjectScope, id: &str, launch: RecoveryLaunch) {
    store.create(scope, id, launch, true, owner(1)).unwrap();
}

fn verify_and_exit(store: &RecoveryStore, scope: &ProjectScope, id: &str, installation: &str) {
    store.record_reference(scope, id, 1, reference(installation)).unwrap();
    store.finish(scope, id, 1, AttemptOutcome::Exited).unwrap();
}

#[test]
fn workbench_recovery_store_reopens_same_database() {
    let state = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let scope = scope();
    let launch = launch(cwd.path());
    let before = {
        let store = RecoveryStore::open(state.path()).unwrap();
        seed(&store, &scope, "session", launch.clone());
        store.record_reference(&scope, "session", 1, reference("installation")).unwrap();
        store.record_process(&scope, "session", 1, process(42, 84)).unwrap();
        store.mark_running(&scope, "session", 1, Some(CliWorkbenchAgentActivity::Working)).unwrap()
    };

    drop(cwd);
    let store = RecoveryStore::open(state.path()).unwrap();
    let record = store.get(&scope, "session").unwrap();
    assert_eq!(record, before);
    assert_eq!(record.launch, launch);
    assert_eq!(record.attempt.unwrap().child, Some(process(42, 84)));
    assert_eq!(record.reference, Some(reference("installation")));
    assert_eq!(store.list(&scope).unwrap(), vec![record]);
}

#[test]
fn workbench_recovery_store_isolates_every_account_and_project_component() {
    let state = tempfile::tempdir().unwrap();
    let store = RecoveryStore::open(state.path()).unwrap();
    let scope = scope();
    let launch = launch(state.path());
    seed(&store, &scope, "session", launch.clone());

    for other in [
        project("remote", "company", "alice", "project"),
        project("platform", "other", "alice", "project"),
        project("platform", "company", "bob", "project"),
        project("platform", "company", "alice", "other"),
    ] {
        assert_eq!(store.get(&other, "session"), Err(Error::NotFound));
        assert_eq!(store.stop(&other, "session"), Err(Error::NotFound));
        assert_eq!(store.disable_auto_resume(&other, "session"), Err(Error::NotFound));
        assert!(store.list(&other).unwrap().is_empty());
        seed(&store, &other, "session", launch.clone());
        store.stop(&other, "session").unwrap();
    }
    assert_eq!(store.list(&scope).unwrap()[0].state, RecoveryState::Starting);
}

#[test]
fn workbench_recovery_store_concurrent_claim_is_unique_on_execution_host() {
    let state = tempfile::tempdir().unwrap();
    let scope = scope();
    let other = project("platform", "company", "bob", "other");
    let launch = launch(state.path());
    let store = RecoveryStore::open(state.path()).unwrap();
    let competing_store = RecoveryStore::open(state.path()).unwrap();
    seed(&store, &scope, "first", launch.clone());
    verify_and_exit(&store, &scope, "first", "first-install");
    seed(&store, &other, "second", launch.clone());
    verify_and_exit(&store, &other, "second", "second-install");

    let barrier = Barrier::new(2);
    let (first, second) = thread::scope(|thread| {
        let claim = thread.spawn(|| {
            barrier.wait();
            store.claim(&scope, "first", "host", RecoveryRequest::Manual, owner(2))
        });
        barrier.wait();
        let second =
            competing_store.claim(&other, "second", "host", RecoveryRequest::Manual, owner(2));
        (claim.join().unwrap(), second)
    });
    let (winner_scope, winner_id, loser_scope, loser_id) = match (first, second) {
        (Ok(winner), Err(Error::Conflict)) => {
            assert_eq!(winner.attempt.unwrap().generation, 2);
            (&scope, "first", &other, "second")
        }
        (Err(Error::Conflict), Ok(winner)) => {
            assert_eq!(winner.attempt.unwrap().generation, 2);
            (&other, "second", &scope, "first")
        }
        result => panic!("expected one claim and one conflict, got {result:?}"),
    };

    store.stop(winner_scope, winner_id).unwrap();
    let reopened = RecoveryStore::open(state.path()).unwrap();
    assert_eq!(
        reopened.claim(loser_scope, loser_id, "host", RecoveryRequest::Manual, owner(3)),
        Err(Error::Conflict)
    );
    let remote = RecoveryLaunch { host_id: "different-host".into(), ..launch };
    seed(&reopened, &scope, "remote", remote);
    verify_and_exit(&reopened, &scope, "remote", "first-install");
    assert_eq!(
        reopened.claim(&scope, "remote", "host", RecoveryRequest::Manual, owner(3)),
        Err(Error::NotEligible)
    );
    reopened.claim(&scope, "remote", "different-host", RecoveryRequest::Manual, owner(3)).unwrap();

    let observed = reopened.get(winner_scope, winner_id).unwrap().attempt.unwrap();
    reopened.release_ended_attempt(winner_scope, winner_id, "host", observed).unwrap();
    reopened.claim(loser_scope, loser_id, "host", RecoveryRequest::Manual, owner(3)).unwrap();
}

#[test]
fn workbench_recovery_store_stop_persists_and_rejects_delayed_updates() {
    let state = tempfile::tempdir().unwrap();
    let scope = scope();
    let store = RecoveryStore::open(state.path()).unwrap();
    seed(&store, &scope, "session", launch(state.path()));
    store.record_reference(&scope, "session", 1, reference("installation")).unwrap();
    store.record_process(&scope, "session", 1, process(42, 84)).unwrap();
    let stopped = store.stop(&scope, "session").unwrap();
    assert_eq!(stopped.state, RecoveryState::Stopped);
    assert!(!stopped.auto_resume);
    drop(store);

    let store = RecoveryStore::open(state.path()).unwrap();
    assert_eq!(store.get(&scope, "session").unwrap(), stopped);
    assert_eq!(store.stop(&scope, "session").unwrap(), stopped);
    assert_eq!(store.mark_running(&scope, "session", 1, None), Err(Error::StaleAttempt));
    assert_eq!(
        store.finish(&scope, "session", 1, AttemptOutcome::Exited),
        Err(Error::StaleAttempt)
    );
    assert_eq!(
        store.record_reference(&scope, "session", 1, reference("installation")),
        Err(Error::StaleAttempt)
    );
    let closed =
        store.release_ended_attempt(&scope, "session", "host", stopped.attempt.unwrap()).unwrap();
    assert_eq!(closed.state, RecoveryState::Stopped);
    assert!(closed.attempt.is_none());
    for request in
        [RecoveryRequest::Manual, RecoveryRequest::Automatic { round: Uuid::from_u128(2) }]
    {
        assert_eq!(
            store.claim(&scope, "session", "host", request, owner(2)),
            Err(Error::NotEligible)
        );
    }
}

#[test]
fn workbench_recovery_store_reaping_compares_observed_identity_and_fences_old_generations() {
    let state = tempfile::tempdir().unwrap();
    let scope = scope();
    let store = RecoveryStore::open(state.path()).unwrap();
    seed(&store, &scope, "session", launch(state.path()));
    store.record_reference(&scope, "session", 1, reference("installation")).unwrap();
    let initial = store.get(&scope, "session").unwrap().attempt.unwrap();
    let registered = store.record_process(&scope, "session", 1, process(42, 84)).unwrap();
    assert_eq!(
        store.release_ended_attempt(&scope, "session", "host", initial),
        Err(Error::StaleAttempt)
    );
    assert_eq!(
        store.claim(&scope, "session", "host", RecoveryRequest::Manual, owner(2)),
        Err(Error::Conflict)
    );
    assert_eq!(
        store.release_ended_attempt(&scope, "session", "wrong-host", registered.attempt.unwrap()),
        Err(Error::NotEligible)
    );
    let interrupted = store
        .release_ended_attempt(&scope, "session", "host", registered.attempt.unwrap())
        .unwrap();
    assert_eq!(interrupted.state, RecoveryState::Interrupted);

    let fresh = store.claim(&scope, "session", "host", RecoveryRequest::Manual, owner(2)).unwrap();
    assert_eq!(fresh.attempt.unwrap().generation, 2);
    assert_eq!(
        store.record_process(&scope, "session", 1, process(43, 86)),
        Err(Error::StaleAttempt)
    );
    assert_eq!(store.mark_running(&scope, "session", 1, None), Err(Error::StaleAttempt));
    assert_eq!(
        store.finish(&scope, "session", 1, AttemptOutcome::Exited),
        Err(Error::StaleAttempt)
    );
    assert_eq!(store.get(&scope, "session").unwrap(), fresh);
}

#[test]
fn workbench_recovery_store_disabled_automatic_choice_persists_without_blocking_manual_retry() {
    let state = tempfile::tempdir().unwrap();
    let scope = scope();
    let store = RecoveryStore::open(state.path()).unwrap();
    seed(&store, &scope, "session", launch(state.path()));
    verify_and_exit(&store, &scope, "session", "installation");
    let automatic = RecoveryRequest::Automatic { round: Uuid::from_u128(2) };
    store.claim(&scope, "session", "host", automatic, owner(2)).unwrap();
    store.finish(&scope, "session", 2, AttemptOutcome::Interrupted).unwrap();
    drop(store);

    let store = RecoveryStore::open(state.path()).unwrap();
    assert_eq!(
        store.claim(&scope, "session", "host", automatic, owner(2)),
        Err(Error::NotEligible)
    );
    store.disable_auto_resume(&scope, "session").unwrap();
    drop(store);

    let store = RecoveryStore::open(state.path()).unwrap();
    assert!(!store.get(&scope, "session").unwrap().auto_resume);
    let next_round = RecoveryRequest::Automatic { round: Uuid::from_u128(3) };
    assert_eq!(
        store.claim(&scope, "session", "host", next_round, owner(3)),
        Err(Error::NotEligible)
    );
    store.claim(&scope, "session", "host", RecoveryRequest::Manual, owner(3)).unwrap();
}

#[test]
fn workbench_recovery_store_limits_automatic_attempts_across_restarts() {
    let state = tempfile::tempdir().unwrap();
    let scope = scope();
    let store = RecoveryStore::open(state.path()).unwrap();
    seed(&store, &scope, "session", launch(state.path()));
    verify_and_exit(&store, &scope, "session", "installation");
    drop(store);

    for round in 2..=6 {
        let store = RecoveryStore::open(state.path()).unwrap();
        let request = RecoveryRequest::Automatic { round: Uuid::from_u128(round) };
        let record = store.claim(&scope, "session", "host", request, owner(round)).unwrap();
        assert_eq!(record.automatic_attempts_exhausted(), round == 6);
        store.finish(&scope, "session", record.generation, AttemptOutcome::Interrupted).unwrap();
    }

    let store = RecoveryStore::open(state.path()).unwrap();
    let request = RecoveryRequest::Automatic { round: Uuid::from_u128(7) };
    assert_eq!(store.claim(&scope, "session", "host", request, owner(7)), Err(Error::NotEligible));
    let record = store.claim(&scope, "session", "host", RecoveryRequest::Manual, owner(7)).unwrap();
    let child = process(42, 84);
    store.record_process(&scope, "session", record.generation, child).unwrap();
    let confirmed = store
        .confirm_native_start(
            &scope,
            "session",
            record.generation,
            child,
            reference("installation"),
        )
        .unwrap();
    assert!(confirmed.can_recover_automatically());
}

#[test]
fn workbench_recovery_store_stops_automatic_attempts_when_history_is_missing() {
    let state = tempfile::tempdir().unwrap();
    let scope = scope();
    let store = RecoveryStore::open(state.path()).unwrap();
    seed(&store, &scope, "session", launch(state.path()));
    verify_and_exit(&store, &scope, "session", "installation");
    let request = RecoveryRequest::Automatic { round: Uuid::from_u128(2) };
    let record = store.claim(&scope, "session", "host", request, owner(2)).unwrap();
    store
        .finish_with_reason(
            &scope,
            "session",
            record.generation,
            AttemptOutcome::Exited,
            Some(CliWorkbenchRecoveryReason::MissingHistory),
        )
        .unwrap();

    let next_request = RecoveryRequest::Automatic { round: Uuid::from_u128(3) };
    assert_eq!(
        store.claim(&scope, "session", "host", next_request, owner(3)),
        Err(Error::NotEligible)
    );
    assert!(store.claim(&scope, "session", "host", RecoveryRequest::Manual, owner(3)).is_ok());
}

#[test]
fn workbench_recovery_store_without_verified_reference_keeps_only_the_label() {
    let state = tempfile::tempdir().unwrap();
    let scope = scope();
    let store = RecoveryStore::open(state.path()).unwrap();
    seed(&store, &scope, "session", launch(state.path()));
    let invalid =
        NativeSessionRef::Codex { id: Uuid::nil(), installation_id: "installation".into() };
    assert_eq!(store.record_reference(&scope, "session", 1, invalid), Err(Error::InvalidRecord));
    store.finish(&scope, "session", 1, AttemptOutcome::Exited).unwrap();
    let record = store.get(&scope, "session").unwrap();
    assert!(record.reference.is_none());
    assert_eq!(record.state, RecoveryState::Exited);
    let automatic = RecoveryRequest::Automatic { round: Uuid::from_u128(2) };
    assert_eq!(
        store.claim(&scope, "session", "host", automatic, owner(2)),
        Err(Error::NotEligible)
    );
}

#[test]
fn workbench_recovery_store_write_failure_is_classified_and_rolls_back() {
    let state = tempfile::tempdir().unwrap();
    let scope = scope();
    let store = RecoveryStore::open(state.path()).unwrap();
    let launch = launch(state.path());
    store
        .database
        .lock()
        .execute_batch(
            "CREATE TRIGGER fail_insert BEFORE INSERT ON workbench_recovery
         BEGIN SELECT RAISE(ABORT, 'local insert failure'); END;",
        )
        .unwrap();
    assert_eq!(
        store.create(&scope, "session", launch.clone(), true, owner(1)),
        Err(Error::Unavailable)
    );
    assert_eq!(store.get(&scope, "session"), Err(Error::NotFound));

    store.database.lock().execute_batch("DROP TRIGGER fail_insert;").unwrap();
    let initial = store.create(&scope, "session", launch, true, owner(1)).unwrap();
    store
        .database
        .lock()
        .execute_batch(
            "CREATE TRIGGER fail_update AFTER UPDATE ON workbench_recovery
         BEGIN SELECT RAISE(FAIL, 'local update failure'); END;",
        )
        .unwrap();
    assert_eq!(
        store.record_reference(&scope, "session", 1, reference("installation")),
        Err(Error::Unavailable)
    );
    let reopened = RecoveryStore::open(state.path()).unwrap();
    assert_eq!(reopened.get(&scope, "session").unwrap(), initial);
    store.database.lock().execute_batch("DROP TRIGGER fail_update;").unwrap();
    reopened.record_reference(&scope, "session", 1, reference("installation")).unwrap();
    let mut replacement = reference("other-installation");
    if let NativeSessionRef::Codex { id, .. } = &mut replacement {
        *id = Uuid::from_u128(2);
    }
    assert_eq!(reopened.record_reference(&scope, "session", 1, replacement), Err(Error::Conflict));
    assert_eq!(store.get(&scope, "session").unwrap().reference, Some(reference("installation")));
}

#[test]
fn workbench_recovery_store_caps_records_per_account_and_project() {
    let state = tempfile::tempdir().unwrap();
    let scope = scope();
    let launch = launch(state.path());
    let store = RecoveryStore::open(state.path()).unwrap();
    for index in 0..MAX_SESSIONS_PER_PROJECT {
        seed(&store, &scope, &format!("session-{index}"), launch.clone());
    }
    assert_eq!(
        store.create(&scope, "overflow", launch.clone(), true, owner(1)),
        Err(Error::AtCapacity)
    );
    let other = project("platform", "company", "bob", "project");
    seed(&store, &other, "overflow", launch);
}

#[cfg(unix)]
#[test]
fn workbench_recovery_store_uses_private_paths_and_rejects_links() {
    use std::os::unix::fs::{MetadataExt as _, symlink};

    let state = tempfile::tempdir().unwrap();
    drop(RecoveryStore::open(state.path()).unwrap());
    let directory = state.path().join(STORE_DIRECTORY);
    let database = directory.join(DATABASE_FILE);
    assert_eq!(fs::metadata(&directory).unwrap().mode() & 0o777, 0o700);
    assert_eq!(fs::metadata(&database).unwrap().mode() & 0o777, 0o600);

    let other = tempfile::tempdir().unwrap();
    symlink(&directory, other.path().join(STORE_DIRECTORY)).unwrap();
    assert!(matches!(RecoveryStore::open(other.path()), Err(Error::Unavailable)));

    let third = tempfile::tempdir().unwrap();
    drop(RecoveryStore::open(third.path()).unwrap());
    let link = third.path().join(STORE_DIRECTORY).join(DATABASE_FILE);
    fs::remove_file(&link).unwrap();
    symlink(database, link).unwrap();
    assert!(matches!(RecoveryStore::open(third.path()), Err(Error::Unavailable)));
}

#[test]
fn acp_native_09_recovery_keeps_tab_intents_separate() {
    let state = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let scope = scope();
    let make_launch = |level: &str| RecoveryLaunch {
        target: RecoveryTarget::Acp {
            agent: "custom-profile".into(),
            options: serde_json::from_value(serde_json::json!({
                "model_source":"cli_local",
                "acp_native_selection":{"backend":"codex","values":[
                    {"address":"model","value":"org/模型 Pro"},
                    {"address":{"config":"effort"},"value":level}
                ]}
            }))
            .unwrap(),
        },
        ..launch(cwd.path())
    };
    let store = RecoveryStore::open(state.path()).unwrap();
    seed(&store, &scope, "first", make_launch("low"));
    seed(&store, &scope, "second", make_launch("high"));
    drop(store);
    let store = RecoveryStore::open(state.path()).unwrap();
    for (id, level) in [("first", "low"), ("second", "high")] {
        let record = store.get(&scope, id).unwrap();
        assert_eq!(record.launch, make_launch(level));
        let snapshot = encode(&record).unwrap();
        for field in ["token", "credential", "authorization", "catalog", "draft", "employee_target"]
        {
            assert!(!snapshot.contains(field));
        }
        let wrong = NativeSessionRef::Acp {
            id: "remote".into(),
            backend: "other".into(),
            installation_id: "install".into(),
        };
        assert!(!wrong.matches_target(&record.launch.target));
    }
    let mut invalid = make_launch("low");
    let RecoveryTarget::Acp { options, .. } = &mut invalid.target else { unreachable!() };
    options.model = Some("provider/client".into());
    assert_eq!(store.create(&scope, "mixed", invalid, true, owner(1)), Err(Error::InvalidRecord));
}

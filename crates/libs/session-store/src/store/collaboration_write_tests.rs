use super::*;
use crate::CollaborationRegistration;
use vw_api_session::{CollaborationDelta, CollaborationSnapshot, CollaborationStatus as Status};

pub(super) fn initial(id: &str) -> CollaborationSnapshot {
    serde_json::from_value(json!({
        "parent_session_id":"parent","parent_message_id":"message-1","request_id":"req",
        "run_id":id,"seq":1,"plan_version":1,"status":"accepted","created_at_ms":1,
        "updated_at_ms":1,"summary":"","actions":[],"attempts":[{
            "step_id":"implement","attempt":1,"version":1,"phase":"implement","dependencies":[],
            "agent_key":"worker","status":"queued","summary":"","actions":[],"evidence_refs":[]
        }]
    }))
    .unwrap()
}

fn change(snapshot: &CollaborationSnapshot, status: Status) -> CollaborationDelta {
    let mut run = snapshot.run.clone();
    run.seq += 1;
    run.updated_at_ms += 1;
    run.status = status;
    let mut attempt = snapshot.attempts[0].clone();
    attempt.status = status;
    if status == Status::Running {
        attempt.started_at_ms = Some(2);
    } else {
        run.finished_at_ms = Some(run.updated_at_ms);
        attempt.finished_at_ms = run.finished_at_ms;
    }
    CollaborationDelta { run, changed_attempts: vec![attempt] }
}

fn setup(db: GlobalDatabase) -> Result<(SessionStore, ProjectScope)> {
    let f = StoreFixture::new(db)?;
    let scope = f.create_project(&f.tenant_a, "collab-write")?;
    f.store.save_session(&scope, &sample_session("parent", "test", 1))?;
    Ok((f.store, scope))
}

fn race(db: GlobalDatabase) -> Result<()> {
    let (store, scope) = setup(db)?;
    let barrier = std::sync::Barrier::new(2);
    let register = |id: &str| {
        barrier.wait();
        store.register_collaboration(&scope, "alice", "digest", false, "worker", &initial(id))
    };
    let (a, b) = std::thread::scope(|s| {
        let t = s.spawn(|| register("a"));
        let b = register("b");
        (t.join().unwrap(), b)
    });
    let (first, replay) = match (a?, b?) {
        (CollaborationRegistration::Created(x), CollaborationRegistration::Existing(y))
        | (CollaborationRegistration::Existing(y), CollaborationRegistration::Created(x)) => (x, y),
        _ => panic!("expected exactly one registration"),
    };
    assert_eq!(first, replay);
    assert!(
        store
            .register_collaboration(&scope, "alice", "different", false, "worker", &first)
            .is_err()
    );
    let delta = change(&first, Status::Running);
    let claim = || {
        barrier.wait();
        store.commit_collaboration(&scope, "alice", "worker", &delta)
    };
    let (a, b) = std::thread::scope(|s| {
        let t = s.spawn(claim);
        let b = claim();
        (t.join().unwrap(), b)
    });
    assert_ne!(a.is_ok(), b.is_ok());
    let running = a.or(b)?;
    assert_eq!(running.run.seq, 2);
    assert!(store.commit_collaboration(&scope, "alice", "worker", &delta).is_err());
    assert!(store.interrupt_collaboration(&scope, "alice", &running, 3, |_| false).is_err());
    let stopped =
        store.interrupt_collaboration(&scope, "alice", &running, 3, |owner| owner == "worker")?;
    assert_eq!(stopped.attempts[0].status, Status::Interrupted);
    let retry = change(&stopped, Status::Running);
    assert!(store.commit_collaboration(&scope, "alice", "worker", &retry).is_err());
    assert!(
        matches!(store.register_collaboration(&scope,"alice","digest",false,"other",&initial("fresh"))?,
        CollaborationRegistration::Existing(s) if s==stopped)
    );
    Ok(())
}

#[test]
fn collab_11_concurrent_registration_claim_and_lost_ack() -> Result<()> {
    let home = tempfile::tempdir()?;
    race(GlobalDatabase::new(home.path().join("db.sqlite3"))?)
}

#[test]
#[ignore = "requires isolated VIBEWINDOW_TEST_POSTGRES_URL in dual-backend regression"]
fn collab_11_postgres_race() -> Result<()> {
    let pg = agent_database::test_support::PostgresTestDatabase::from_environment()?;
    let result = race(pg.database().clone());
    pg.cleanup()?;
    result
}

#[test]
fn collab_11_rollback_child_evidence_cancel_and_delete() -> Result<()> {
    let home = tempfile::tempdir()?;
    let db = GlobalDatabase::new(home.path().join("db.sqlite3"))?;
    let (store, scope) = setup(db.clone())?;
    let first = initial("run");
    store.register_collaboration(&scope, "alice", "digest", false, "worker", &first)?;
    let conn = db.connect_sqlite()?;
    conn.execute_batch(
        "CREATE TRIGGER fail_event BEFORE INSERT ON session_collaboration_events
        BEGIN SELECT RAISE(ABORT,'injected'); END;",
    )?;
    let commit = |d: &CollaborationDelta| store.commit_collaboration(&scope, "alice", "worker", d);
    let load = || store.load_collaboration_snapshot(&scope, "alice", "parent", "run");
    let claim = change(&first, Status::Running);
    assert!(commit(&claim).is_err());
    assert_eq!(load()?.unwrap(), first);
    assert_eq!(
        conn.query_row(
            "SELECT count(*) FROM session_collaboration_attempts WHERE owner_id IS NOT NULL",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        0
    );
    conn.execute_batch("DROP TRIGGER fail_event")?;
    let running = commit(&claim)?;
    let mut link = change(&running, Status::Running);
    link.changed_attempts[0].child_session_id = Some("child".into());
    assert!(store.commit_collaboration(&scope, "alice", "other", &link).is_err());
    let linked = commit(&link)?;
    let mut done = change(&linked, Status::Succeeded);
    done.changed_attempts[0].evidence_refs.push("artifact-1".into());
    let mut stale = done.clone();
    stale.changed_attempts[0].version += 1;
    assert!(commit(&stale).is_err());
    let cancelled = commit(&change(&linked, Status::Cancelled))?;
    assert!(commit(&done).is_err());
    assert_eq!(load()?.unwrap(), cancelled);
    assert_eq!(
        conn.query_row("SELECT count(*) FROM session_collaboration_events", [], |r| r
            .get::<_, i64>(0))?,
        4
    );
    store.delete_session(&scope, "parent")?;
    assert!(commit(&done).is_err());
    assert!(load()?.is_none());
    Ok(())
}

#[test]
fn collab_11_new_parent_replay_and_single_result() -> Result<()> {
    let home = tempfile::tempdir()?;
    let db = GlobalDatabase::new(home.path().join("db.sqlite3"))?;
    let (store, scope) = setup(db.clone())?;
    let first = initial("run");
    store.register_collaboration(&scope, "alice", "digest", true, "worker", &first)?;
    store.save_session(&scope, &sample_session("other", "other", 2))?;
    let mut duplicate = initial("retry");
    duplicate.run.parent_session_id = "other".into();
    assert!(
        matches!(store.register_collaboration(&scope,"alice","digest",true,"second",&duplicate)?,
        CollaborationRegistration::Existing(s) if s==first)
    );
    let commit = |d: &CollaborationDelta| store.commit_collaboration(&scope, "alice", "worker", d);
    let running = commit(&change(&first, Status::Running))?;
    let mut done = change(&running, Status::Succeeded);
    done.changed_attempts[0].evidence_refs.push("report".into());
    let result = commit(&done)?;
    assert!(commit(&done).is_err());
    assert_eq!(store.load_collaboration_snapshot(&scope, "alice", "parent", "run")?, Some(result));
    let json: String = db.connect_sqlite()?.query_row(
        "SELECT delta_json FROM session_collaboration_events WHERE seq=3",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(serde_json::from_str::<CollaborationDelta>(&json)?, done);
    Ok(())
}

#[test]
fn collab_11_delete_races_completion() -> Result<()> {
    let home = tempfile::tempdir()?;
    let db = GlobalDatabase::new(home.path().join("db.sqlite3"))?;
    let (store, scope) = setup(db.clone())?;
    let first = initial("run");
    store.register_collaboration(&scope, "alice", "digest", false, "worker", &first)?;
    let commit = |d: &CollaborationDelta| store.commit_collaboration(&scope, "alice", "worker", d);
    let running = commit(&change(&first, Status::Running))?;
    let mut done = change(&running, Status::Succeeded);
    done.changed_attempts[0].evidence_refs.push("report".into());
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|s| {
        let completion = s.spawn(|| {
            barrier.wait();
            commit(&done)
        });
        barrier.wait();
        assert!(store.delete_session(&scope, "parent").unwrap());
        if let Ok(result) = completion.join().unwrap() {
            assert_eq!(result.run.seq, 3);
        }
    });
    assert!(commit(&done).is_err());
    for table in [
        "session_collaboration_runs",
        "session_collaboration_attempts",
        "session_collaboration_events",
    ] {
        assert_eq!(scoped_row_count(&db, table, &scope)?, 0);
    }
    Ok(())
}

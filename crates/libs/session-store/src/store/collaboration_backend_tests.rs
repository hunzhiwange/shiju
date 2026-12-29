use super::collaboration_write_tests::initial;
use super::*;
use crate::{CollaborationCursor, CollaborationRegistration};
use vw_api_session::{CollaborationDelta, CollaborationSnapshot, CollaborationStatus as Status};

#[test]
fn collab_40_sqlite_transactions_and_recovery() -> Result<()> {
    let home = tempfile::tempdir()?;
    let open = || GlobalDatabase::new(home.path().join("collaboration.sqlite3"));
    backend_cases(open()?, open)
}

#[test]
#[ignore = "requires VIBEWINDOW_TEST_POSTGRES_URL; run collab_40_postgres_ with --ignored"]
fn collab_40_postgres_transactions_and_recovery() -> Result<()> {
    let pg = agent_database::test_support::PostgresTestDatabase::from_environment()
        .map_err(|_| anyhow::anyhow!("isolated PostgreSQL test database required"))?;
    let mut probe = pg.database().connect_postgres()?;
    let schema: String = probe.query_one("SELECT current_schema()::text", &[])?.try_get(0)?;
    assert!(schema.starts_with("vw_test_"));
    let result = backend_cases(pg.database().clone(), || {
        let db = pg.reopen()?;
        let reopened: String =
            db.connect_postgres()?.query_one("SELECT current_schema()::text", &[])?.try_get(0)?;
        assert_eq!(schema, reopened);
        Ok(db)
    });
    pg.cleanup()?;
    let removed: bool =
        probe.query_one("SELECT to_regnamespace($1::text) IS NULL", &[&schema])?.try_get(0)?;
    assert!(removed);
    result
}

fn transition(current: &CollaborationSnapshot, status: Status) -> CollaborationDelta {
    let mut run = current.run.clone();
    run.seq += 1;
    run.updated_at_ms += 1;
    let mut step = current.attempts.last().unwrap().clone();
    step.status = status;
    run.status = Status::Running;
    match status {
        Status::Running => step.started_at_ms = Some(run.updated_at_ms),
        Status::Returned => step.finished_at_ms = Some(run.updated_at_ms),
        Status::Cancelled | Status::Succeeded => {
            run.status = status;
            run.finished_at_ms = Some(run.updated_at_ms);
            step.finished_at_ms = run.finished_at_ms;
        }
        _ => unreachable!(),
    }
    CollaborationDelta { run, changed_attempts: vec![step] }
}

fn race(
    store: &SessionStore,
    scope: &ProjectScope,
    left: &CollaborationDelta,
    right: &CollaborationDelta,
) -> Result<CollaborationSnapshot> {
    let gate = std::sync::Barrier::new(2);
    let commit = |delta: &CollaborationDelta| {
        gate.wait();
        store.commit_collaboration(scope, "alice", "worker", delta)
    };
    std::thread::scope(|threads| {
        let other = threads.spawn(|| commit(left));
        let local = commit(right);
        match (other.join().unwrap(), local) {
            (Ok(winner), Err(error)) | (Err(error), Ok(winner)) => {
                assert_eq!(error.root_cause().to_string(), "collaboration write conflict");
                Ok(winner)
            }
            _ => panic!("exactly one transition must commit"),
        }
    })
}

fn backend_cases(
    db: GlobalDatabase,
    reopen: impl FnOnce() -> Result<GlobalDatabase>,
) -> Result<()> {
    let fixture = StoreFixture::new(db)?;
    let scope = fixture.create_project(&fixture.tenant_a, "revision")?;
    let other = fixture.create_project(&fixture.tenant_a, "other")?;
    let store = &fixture.store;
    let mut parent = sample_session("parent", "Review", 1);
    let mut prompt = message("Revise");
    prompt.role = ChatRole::User;
    parent.messages.push(prompt);
    parent.message_ids.push(Some("message-2".into()));
    store.save_session(&scope, &parent)?;
    store.save_session(&other, &parent)?;
    let first = initial("a");
    let mut second = initial("b");
    second.run.request_id = "req-2".into();
    second.run.parent_message_id = "message-2".into();
    for snapshot in [&first, &second] {
        assert!(matches!(
            store.register_collaboration(&scope, "alice", "digest", false, "worker", snapshot)?,
            CollaborationRegistration::Created(created) if &created == snapshot
        ));
    }
    let conflict =
        store.register_collaboration(&scope, "alice", "changed", false, "worker", &second);
    assert_eq!(conflict.err().unwrap().root_cause().to_string(), "collaboration write conflict");
    let commit =
        |delta: &CollaborationDelta| store.commit_collaboration(&scope, "alice", "worker", delta);
    let pending = commit(&transition(&first, Status::Running))?;
    let claim = transition(&second, Status::Running);
    let running = race(store, &scope, &claim, &claim)?;
    let returned = commit(&transition(&running, Status::Returned))?;
    let mut revision = transition(&returned, Status::Running);
    revision.run.plan_version = 2;
    let mut queued = second.attempts[0].clone();
    queued.attempt = 2;
    queued.version = 2;
    revision.changed_attempts = vec![queued];
    let revised = commit(&revision)?;
    let active = commit(&transition(&revised, Status::Running))?;
    let mut stale = transition(&active, Status::Succeeded);
    stale.run.plan_version = 1;
    assert_eq!(commit(&stale).unwrap_err().root_cause().to_string(), "stale collaboration");
    stale.run.plan_version = 2;
    stale.changed_attempts[0].version = 1;
    assert_eq!(commit(&stale).unwrap_err().root_cause().to_string(), "attempt identity changed");

    // The success invariant runs after the attempt update and event insert.
    // A rollback must also restore the owner so the next callback can commit.
    let cancel = transition(&active, Status::Cancelled);
    let mut invalid = cancel.clone();
    invalid.run.status = Status::Succeeded;
    assert_eq!(commit(&invalid).unwrap_err().root_cause().to_string(), "incomplete collaboration");
    assert_eq!(
        store.load_collaboration_snapshot(&scope, "alice", "parent", "b")?,
        Some(active.clone())
    );
    assert_eq!(scoped_row_count(&fixture.database, "session_collaboration_events", &scope)?, 7);
    let mut done = transition(&active, Status::Succeeded);
    done.changed_attempts[0].evidence_refs.push("report-v2".into());
    let final_state = race(store, &scope, &cancel, &done)?;
    let expected = match final_state.run.status {
        Status::Cancelled => &cancel,
        Status::Succeeded => &done,
        _ => panic!("expected a terminal winner"),
    };
    let events = store.recent_collaboration_events(&scope, "alice", &final_state.run)?;
    assert_eq!(events.iter().map(|d| d.run.seq).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6]);
    assert_eq!(events.last(), Some(expected));
    assert_eq!(events[3], revision);
    assert_eq!(
        final_state.attempts,
        [returned.attempts[0].clone(), expected.changed_attempts[0].clone()]
    );
    let page = store.list_collaboration_runs(&scope, "alice", Some("parent"), None, None, 1)?;
    assert_eq!(page, [final_state.run.clone()]);
    let cursor = CollaborationCursor {
        created_at_ms: page[0].created_at_ms,
        run_id: page[0].run_id.clone(),
    };
    let tail =
        store.list_collaboration_runs(&scope, "alice", Some("parent"), None, Some(&cursor), 1)?;
    assert_eq!(tail, [pending.run.clone()]);
    drop(fixture);

    let db = reopen()?;
    let store = SessionStore::new(db.clone())?;
    assert_eq!(
        store.list_collaboration_runs(&scope, "alice", Some("parent"), None, None, 1)?,
        page
    );
    assert_eq!(
        store.list_collaboration_runs(&scope, "alice", Some("parent"), None, Some(&cursor), 1)?,
        tail
    );
    assert_eq!(
        store.list_collaboration_runs(
            &scope,
            "alice",
            Some("parent"),
            Some("message-2"),
            None,
            10
        )?,
        page
    );
    let other_user = ProjectScope::new(
        scope.tenant_scope().clone().with_user_id(vw_api_transport::UserId::new("42")?),
        scope.project_id().clone(),
    )?;
    for (project, principal) in [(&scope, "bob"), (&other, "alice"), (&other_user, "alice")] {
        assert!(
            store.list_collaboration_runs(project, principal, None, None, None, 10)?.is_empty()
        );
        assert!(store.load_collaboration_snapshot(project, principal, "parent", "b")?.is_none());
    }
    assert_eq!(store.recent_collaboration_events(&scope, "alice", &final_state.run)?, events);
    assert_eq!(
        store.load_collaboration_snapshot(&scope, "alice", "parent", "b")?,
        Some(final_state)
    );
    let recovered = store.load_collaboration_snapshot(&scope, "alice", "parent", "a")?.unwrap();
    assert_eq!(recovered, pending);
    let interrupted = store
        .interrupt_collaboration(&scope, "alice", &recovered, 10, |owner| owner == "worker")?;
    assert_eq!(interrupted.run.status, Status::Interrupted);
    assert_eq!(interrupted.attempts[0].status, Status::Interrupted);
    assert_eq!(
        store.load_collaboration_snapshot(&scope, "alice", "parent", "a")?,
        Some(interrupted)
    );
    // Delete a still-active run so a terminal guard cannot mask a missing cascade.
    let mut third = initial("c");
    third.run.request_id = "req-3".into();
    store.register_collaboration(&scope, "alice", "digest-3", false, "worker", &third)?;
    let in_flight = store.commit_collaboration(
        &scope,
        "alice",
        "worker",
        &transition(&third, Status::Running),
    )?;
    assert!(store.delete_session(&scope, "parent")?);
    let late = store.commit_collaboration(
        &scope,
        "alice",
        "worker",
        &transition(&in_flight, Status::Succeeded),
    );
    assert_eq!(late.unwrap_err().root_cause().to_string(), "collaboration write conflict");
    for table in [
        "session_collaboration_runs",
        "session_collaboration_attempts",
        "session_collaboration_events",
    ] {
        assert_eq!(scoped_row_count(&db, table, &scope)?, 0);
    }
    Ok(())
}

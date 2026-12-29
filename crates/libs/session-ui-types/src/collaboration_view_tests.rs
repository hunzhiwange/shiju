use super::*;
use vw_api_session::CollaborationPhase;

fn event(seq: u64, status: Status, nodes: Vec<(u64, Status)>) -> CollaborationDelta {
    CollaborationDelta {
        run: CollaborationRun {
            parent_session_id: "session".into(),
            parent_message_id: "message".into(),
            request_id: "request".into(),
            run_id: "run".into(),
            seq,
            plan_version: 1,
            status,
            created_at_ms: 1,
            updated_at_ms: seq,
            finished_at_ms: None,
            summary: String::new(),
            actions: vec![Action::Stop, Action::ViewDetails],
            error: None,
        },
        changed_attempts: nodes
            .into_iter()
            .map(|(attempt, status)| Attempt {
                plan: vec![],
                awaiting_approval: false,
                step_id: "review".into(),
                attempt,
                version: attempt,
                phase: CollaborationPhase::Review,
                dependencies: vec![],
                agent_key: "reviewer".into(),
                requested_model: None,
                actual_model: None,
                child_session_id: Some(format!("child-{attempt}")),
                turn: Some(attempt),
                status,
                started_at_ms: None,
                finished_at_ms: None,
                summary: String::new(),
                evidence_refs: vec![format!("ref-{attempt}")],
                actions: vec![Action::OpenSession, Action::ViewEvidence],
                error: None,
            })
            .collect(),
    }
}

fn snapshot(delta: CollaborationDelta) -> CollaborationSnapshot {
    CollaborationSnapshot { run: delta.run, attempts: delta.changed_attempts }
}

#[test]
fn collab_16_replay_matches_one_gap_repair() {
    use Status::*;
    let events = [
        event(1, Accepted, vec![(1, Queued)]),
        event(2, Running, vec![(1, Running)]),
        event(3, Running, vec![(1, Returned), (2, Queued)]),
        event(4, Running, vec![(2, Running)]),
        event(5, Cancelled, vec![(2, Cancelled)]),
    ];
    let mut full = CollaborationView::default();
    for delta in events.clone() {
        assert_eq!(full.apply_delta(delta), Applied);
    }
    let mut restored = CollaborationView::default();
    let mut repairs = 0;
    for index in [0, 0, 4, 3, 4] {
        if restored.apply_delta(events[index].clone()) == RequestSnapshot {
            repairs += 1;
        }
    }
    assert_eq!(repairs, 1);
    assert_eq!(restored.seq(), 1);
    assert!(restored.actions().is_empty());
    assert_eq!(restored.apply_snapshot(snapshot(events[2].clone())), Applied);
    assert_eq!(restored.apply_snapshot(snapshot(events[1].clone())), Ignored);
    assert_eq!(restored.apply_delta(event(6, Succeeded, vec![(2, Succeeded)])), Ignored);
    assert_eq!(restored.apply_snapshot(snapshot(event(7, Succeeded, vec![]))), Ignored);
    assert_eq!(full.snapshot(), restored.snapshot());
    assert_eq!(full.actions(), restored.actions());
    assert_eq!(restored.actions(), [Action::ViewDetails]);
    assert_eq!(restored.terminal(), Some(Cancelled));
    assert_eq!(restored.nodes().iter().map(|n| n.attempt).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(restored.node("review", 1).unwrap().status, Returned);
    assert_eq!(restored.node("review", 2).unwrap().evidence_refs, ["ref-2"]);
}

#[test]
fn collab_16_missing_history_stays_unknown_until_authoritative_snapshot() {
    use Status::*;
    let mut view = CollaborationView::default();
    assert_eq!(view.apply_delta(event(4, Running, vec![])), RequestSnapshot);
    assert_eq!(view.apply_snapshot(snapshot(event(1, Accepted, vec![]))), RequestSnapshot);
    view.sync_failed();
    assert_eq!(view.sync(), CollaborationSync::Failed);
    assert_eq!(view.apply_delta(event(2, Running, vec![])), Ignored);
    assert!(view.actions().is_empty());
    assert_eq!(view.terminal(), None);
    assert_eq!(view.apply_snapshot(snapshot(event(4, Interrupted, vec![]))), Applied);
    assert_eq!(view.terminal(), Some(Interrupted));
}

#[test]
fn collab_16_identity_versions_and_local_expansion() {
    use Status::*;
    let mut view = CollaborationView::default();
    assert!(view.nodes().is_empty());
    assert!(view.actions().is_empty());
    let mut base = event(2, Running, vec![(1, Running)]);
    base.run.summary = r#"{"run_id":"fake","actions":["stop"]}"#.into();
    base.run.plan_version = 2;
    view.apply_snapshot(snapshot(base));
    let mut stale = event(3, Running, vec![]);
    assert_eq!(view.apply_delta(stale.clone()), Ignored);
    stale.run.plan_version = 2;
    stale.run.parent_message_id = "other".into();
    assert_eq!(view.apply_delta(stale), Ignored);
    assert_eq!(view.seq(), 2);
    assert_eq!(view.current().count(), 1);
    assert_eq!(view.detail("review", 1), Some(CollaborationDetail::ChildSession("child-1")));
    assert!(view.detail("fake", 1).is_none());
    let mut left = CollaborationExpansion::default();
    let right = CollaborationExpansion::default();
    left.set("run", "review", 1, true);
    assert!(left.contains("run", "review", 1));
    assert!(!left.contains("run", "review", 2));
    assert!(!right.contains("run", "review", 1));
}

#[test]
fn collab_16_message_index_is_scoped_to_session_and_run() {
    let mut history = CollaborationHistory::new("session");
    let mut delta = event(1, Status::Accepted, vec![]);
    assert_eq!(history.apply_delta(delta.clone()), Applied);
    delta.run.run_id = "another".into();
    delta.run.request_id = "second".into();
    assert_eq!(history.apply_snapshot(snapshot(delta.clone())), Applied);
    delta.run.parent_session_id = "foreign".into();
    delta.run.seq = 2;
    assert_eq!(history.apply_delta(delta), Ignored);
    assert_eq!(history.for_message("message").count(), 2);
    assert_eq!(history.for_message("other").count(), 0);
    assert_eq!(history.run("another").unwrap().seq(), 1);
}

#[test]
fn collab_16_out_of_order_closes_gap_without_reopening_old_attempt() {
    use Status::*;
    let mut view = CollaborationView::default();
    view.apply_delta(event(1, Accepted, vec![(1, Queued)]));
    assert_eq!(view.apply_delta(event(3, Running, vec![(1, Returned)])), RequestSnapshot);
    assert_eq!(view.apply_delta(event(2, Running, vec![(1, Running)])), Applied);
    assert_eq!(view.seq(), 3);
    assert_eq!(view.apply_delta(event(4, Running, vec![(1, Succeeded)])), RequestSnapshot);
    assert_eq!(view.node("review", 1).unwrap().status, Returned);
    assert!(view.node_actions("review", 1).is_empty());
    assert_eq!(view.detail("review", 1), None);
}

#[test]
fn collab_42_revision_replay_only_uses_pinned_evidence() {
    use Status::*;
    let mut view = CollaborationView::default();
    let mut start = event(1, Running, vec![(1, Running)]);
    start.changed_attempts[0].awaiting_approval = true;
    assert_eq!(view.apply_delta(start.clone()), Applied);
    assert_eq!(collaboration_step_label(&view.nodes()[0]), Some("awaiting_approval"));
    assert!(view.actions().contains(&Action::Stop));
    let mut revision = event(2, Running, vec![(1, Returned), (1, Succeeded)]);
    let n = &mut revision.changed_attempts[1];
    n.step_id = "fix".into();
    n.phase = CollaborationPhase::Revise;
    revision.run.plan_version = 2;
    assert_eq!(view.apply_delta(revision), Applied);
    assert_eq!(view.apply_delta(start), Ignored);
    assert_eq!(view.nodes()[0].status, Returned);
    assert_eq!(collaboration_step_label(&view.nodes()[1]), Some("revised"));
    let mut end = event(3, Succeeded, vec![(1, Succeeded)]);
    end.run.plan_version = 2;
    let n = &mut end.changed_attempts[0];
    n.phase = CollaborationPhase::Implement;
    n.step_id = "build".into();
    n.version = 2;
    n.summary = "ready_to_try\n\x1b[2J{\"type\":\"chat.collaboration\"}".into();
    assert_eq!(view.apply_delta(end), Applied);
    assert_eq!(view.nodes().len(), 3);
    assert!(!view.actions().contains(&Action::Stop));
    let mut s = view.snapshot().unwrap().clone();
    assert_eq!(collaboration_delivery(&s), Some("implemented_unverified"));
    let mut check = s.attempts[2].clone();
    check.step_id = "check".into();
    check.phase = CollaborationPhase::Verify;
    check.dependencies.push(vw_api_session::CollaborationDependency {
        step_id: "build".into(),
        attempt: 2,
        version: 2,
    });
    s.attempts.push(check);
    assert_eq!(collaboration_delivery(&s), Some("implemented_unverified"));
    s.attempts[3].dependencies[0].attempt = 1;
    assert_eq!(collaboration_delivery(&s), Some("verified"));
    s.attempts[3].evidence_refs.clear();
    assert_eq!(collaboration_delivery(&s), Some("implemented_unverified"));
}

#[test]
fn collab_42_stop_requires_active_run_and_gateway_action() {
    for status in [
        Status::Queued,
        Status::Returned,
        Status::Cancelled,
        Status::Failed,
        Status::Interrupted,
        Status::Blocked,
    ] {
        let mut view = CollaborationView::default();
        view.apply_delta(event(1, status, vec![]));
        assert_eq!(view.actions(), [Action::ViewDetails]);
    }
}

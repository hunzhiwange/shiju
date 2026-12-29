use super::state::*;
use vw_api_session::{
    CollaborationDependency as Key, CollaborationError as Error, CollaborationPhase::*,
    CollaborationStatus::*,
};

fn key(id: &str) -> Key {
    Key { step_id: id.into(), attempt: 1, version: 1 }
}
fn step(id: &str, phase: vw_api_session::CollaborationPhase) -> Step {
    Step { key: key(id), phase, dependencies: vec![] }
}
fn chain() -> Machine {
    Machine::linear(vec![
        step("build", Implement),
        step("check", Verify),
        step("summary", Summarize),
    ])
    .unwrap()
}
fn report() -> Event {
    Event::Completed(Delivery::Execution {
        report: "report".into(),
        artifacts: vec!["patch".into()],
    })
}
fn pass() -> Event {
    Event::Completed(Delivery::Verification { result: Verdict::Passed, evidence: "test".into() })
}

#[test]
fn collab_10_success_requires_verified_execution() {
    let mut m = chain();
    for (id, done) in [
        ("build", report()),
        ("check", pass()),
        ("summary", Event::Completed(Delivery::Summary("answer".into()))),
    ] {
        assert_eq!(m.ready(), vec![key(id)]);
        assert_eq!(
            m.apply(Source::Scheduler, &key(id), Event::Start).unwrap().actions,
            vec![Action::Launch(key(id))]
        );
        assert_eq!(m.status(), Running);
        assert!(!m.evidence().trial_ready);
        m.apply(Source::Runtime, &key(id), done).unwrap();
    }
    assert_eq!(m.status(), Succeeded);
    assert!(m.evidence().trial_ready);
    assert_eq!(m.evidence().deliveries.len(), 3);
    assert!(m.cancel().actions.is_empty());
    assert_eq!(m.status(), Succeeded);
}

#[test]
fn collab_10_event_guards_and_duplicate_callbacks() {
    let events = [
        Event::Start,
        Event::AwaitApproval,
        Event::Approved,
        Event::Denied,
        Event::ApprovalTimeout,
        report(),
        Event::Failed,
        Event::Interrupted(vec![]),
        Event::Unknown,
    ];
    for (prefix, allowed) in [
        (vec![], vec![0]),
        (vec![Event::Start], vec![1, 5, 6, 7, 8]),
        (vec![Event::Start, Event::AwaitApproval], vec![2, 3, 4, 6, 7, 8]),
        (vec![Event::Start, report()], vec![]),
    ] {
        for (i, event) in events.iter().enumerate() {
            let mut m = chain();
            for e in &prefix {
                m.apply(
                    if matches!(e, Event::Start) { Source::Scheduler } else { Source::Runtime },
                    &key("build"),
                    e.clone(),
                )
                .unwrap();
            }
            let before = m.clone();
            let source = match i {
                0 => Source::Scheduler,
                2..=4 => Source::Approval,
                _ => Source::Runtime,
            };
            let result = m.apply(source, &key("build"), event.clone());
            assert_eq!(result.is_ok(), allowed.contains(&i));
            if result.is_err() {
                assert_eq!(before, m);
            }
        }
    }
}

#[test]
fn collab_10_rejected_chain_never_launches_successor() {
    for done in [
        Event::Completed(Delivery::Missing),
        pass(),
        Event::Completed(Delivery::Execution { report: " ".into(), artifacts: vec![] }),
        Event::Unknown,
        Event::Failed,
    ] {
        let mut m = chain();
        for stale in
            [Key { attempt: 2, ..key("build") }, Key { version: 2, ..key("build") }, key("check")]
        {
            assert!(m.apply(Source::Scheduler, &stale, Event::Start).is_err());
            assert!(m.apply(Source::Runtime, &stale, report()).is_err());
        }
        m.apply(Source::Scheduler, &key("build"), Event::Start).unwrap();
        let change = m.apply(Source::Runtime, &key("build"), done).unwrap();
        assert!(change.actions.is_empty());
        assert_eq!(m.state(&key("check")), Some(State::Blocked));
        assert!(m.ready().is_empty());
        assert!(m.apply(Source::Scheduler, &key("check"), Event::Start).is_err());
        assert!(matches!(m.status(), Blocked | Interrupted | Failed));
    }
}

#[test]
fn collab_10_cancellation_wins_before_commit() {
    let mut m = chain();
    m.apply(Source::Scheduler, &key("build"), Event::Start).unwrap();
    m.apply(Source::Runtime, &key("build"), Event::AwaitApproval).unwrap();
    assert_eq!(m.cancel().actions, vec![Action::Stop(key("build"))]);
    assert_eq!(m.status(), Cancelled);
    assert!(m.apply(Source::Runtime, &key("build"), report()).is_err());
    assert!(m.apply(Source::Scheduler, &key("check"), Event::Start).is_err());
    assert!(m.cancel().changes.is_empty());
    assert!(m.evidence().deliveries.is_empty());
}

#[test]
fn collab_10_no_trial_from_summary_or_unrelated_check() {
    for verify in [false, true] {
        let mut steps = vec![step("build", Implement)];
        if verify {
            steps.push(step("check", Verify));
        }
        steps.push(step("summary", Summarize));
        let mut m = Machine::new(steps).unwrap();
        for id in ["build", "check", "summary"] {
            if id == "check" && !verify {
                continue;
            }
            m.apply(Source::Scheduler, &key(id), Event::Start).unwrap();
            m.apply(
                Source::Runtime,
                &key(id),
                match id {
                    "build" => report(),
                    "check" => pass(),
                    _ => Event::Completed(Delivery::Summary("ready to try".into())),
                },
            )
            .unwrap();
        }
        assert_eq!(m.status(), Succeeded);
        assert!(!m.evidence().trial_ready);
    }
}

#[test]
fn collab_10_join_and_interrupted_artifacts() {
    let mut join = step("join", Implement);
    join.dependencies = vec![key("a"), key("b")];
    let mut m = Machine::new(vec![join, step("a", Delegate), step("b", Delegate)]).unwrap();
    for id in ["a", "b"] {
        m.apply(Source::Scheduler, &key(id), Event::Start).unwrap();
    }
    m.apply(Source::Runtime, &key("a"), Event::Completed(Delivery::Report("a".into()))).unwrap();
    assert!(m.apply(Source::Scheduler, &key("join"), Event::Start).is_err());
    m.apply(Source::Runtime, &key("b"), Event::Interrupted(vec!["partial".into()])).unwrap();
    assert_eq!(m.evidence().partial, vec![(key("b"), vec![String::from("partial")])]);
    assert_eq!(m.status(), Interrupted);
}

#[test]
fn collab_10_return_only_unlocks_revision_with_new_artifact() {
    let rejection = Event::Completed(Delivery::Review {
        result: ReviewResult::ChangesRequested,
        report: "issues".into(),
    });
    let mut direct =
        Machine::linear(vec![step("review", Review), step("build", Implement)]).unwrap();
    direct.apply(Source::Scheduler, &key("review"), Event::Start).unwrap();
    direct.apply(Source::Runtime, &key("review"), rejection.clone()).unwrap();
    assert_eq!(direct.state(&key("review")), Some(State::Returned));
    assert_eq!(direct.status(), Blocked);
    assert!(direct.ready().is_empty());

    for (version, artifact, valid) in [(1, "new", false), (2, "old", false), (2, "new", true)] {
        let mut build = step("build", Implement);
        build.key.version = 2;
        let mut m =
            Machine::linear(vec![step("review", Review), step("revise", Revise), build.clone()])
                .unwrap();
        m.apply(Source::Scheduler, &key("review"), Event::Start).unwrap();
        m.apply(Source::Runtime, &key("review"), rejection.clone()).unwrap();
        assert_eq!(m.ready(), vec![key("revise")]);
        m.apply(Source::Scheduler, &key("revise"), Event::Start).unwrap();
        m.apply(
            Source::Runtime,
            &key("revise"),
            Event::Completed(Delivery::Revision {
                version,
                original: "old".into(),
                artifact: artifact.into(),
            }),
        )
        .unwrap();
        assert!(m.apply(Source::Scheduler, &key("build"), Event::Start).is_err());
        assert_eq!(m.apply(Source::Scheduler, &build.key, Event::Start).is_ok(), valid);
    }
}

#[test]
fn collab_10_approval_failures_stop_owned_run() {
    for event in [Event::Denied, Event::ApprovalTimeout] {
        let mut m = chain();
        m.apply(Source::Scheduler, &key("build"), Event::Start).unwrap();
        m.apply(Source::Runtime, &key("build"), Event::AwaitApproval).unwrap();
        assert_eq!(
            m.apply(Source::Approval, &key("build"), event).unwrap().actions,
            vec![Action::Stop(key("build"))]
        );
        assert_eq!(m.status(), Blocked);
        assert!(m.apply(Source::Approval, &key("build"), Event::Approved).is_err());
    }
}

#[test]
fn collab_10_unknown_and_failed_verification_block_summary() {
    for (result, status) in [(Verdict::Failed, Failed), (Verdict::Unknown, Blocked)] {
        let mut m = chain();
        m.apply(Source::Scheduler, &key("build"), Event::Start).unwrap();
        m.apply(Source::Runtime, &key("build"), report()).unwrap();
        m.apply(Source::Scheduler, &key("check"), Event::Start).unwrap();
        m.apply(
            Source::Runtime,
            &key("check"),
            Event::Completed(Delivery::Verification { result, evidence: "checks".into() }),
        )
        .unwrap();
        assert_eq!(m.status(), status);
        assert!(!m.evidence().trial_ready);
        assert!(m.ready().is_empty());
    }
}

#[test]
fn collab_10_only_owned_runtime_can_complete() {
    let mut m = chain();
    m.apply(Source::Scheduler, &key("build"), Event::Start).unwrap();
    for source in [Source::ModelText, Source::ToolOutput, Source::Approval, Source::Scheduler] {
        assert!(m.apply(source, &key("build"), report()).is_err());
        assert!(m.ready().is_empty());
    }
    m.cancel();
    assert!(m.apply(Source::Runtime, &key("build"), report()).is_err());
    assert_eq!(m.status(), Cancelled);
}

#[test]
fn collab_28_unknown_write_and_late_success_never_restart() {
    let mut m = chain();
    m.apply(Source::Scheduler, &key("build"), Event::Start).unwrap();
    m.apply(Source::Runtime, &key("build"), Event::Interrupted(vec!["patch".into()])).unwrap();
    let closed = m.clone();
    assert!(m.apply(Source::Runtime, &key("build"), report()).is_err());
    assert_eq!(m, closed);
    assert!(m.ready().is_empty());
    assert_eq!(m.status(), Interrupted);
    assert!(!m.evidence().trial_ready);
}

#[test]
fn collab_28_rejected_revision_blocks_implementation() {
    let mut build = step("build", Implement);
    build.key.version = 2;
    let mut m = Machine::linear(vec![step("change", Revise), build]).unwrap();
    m.apply(Source::Scheduler, &key("change"), Event::Start).unwrap();
    m.block(&key("change"), Error::BudgetExceeded).unwrap();
    assert_eq!(m.error(), Some(Error::BudgetExceeded));
    assert_eq!(m.status(), Blocked);
    assert!(m.ready().is_empty());
}

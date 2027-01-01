use super::*;
use session_engine::collaboration::plan::{self, Action::*, Requirements};
use vw_api_session::CollaborationModelSource;

fn setup(limit: Option<usize>) -> (Workflow, Machine) {
    setup_with_role(limit, "worker")
}

fn setup_with_role(limit: Option<usize>, profile: &str) -> (Workflow, Machine) {
    let catalog = vec![CollaborationAgent {
        key: profile.into(),
        display_name: "Worker".into(),
        runtime: "native".into(),
        effective_model: Some("p/m".into()),
        model_source: CollaborationModelSource::Forced,
        unavailable_reason: None,
    }];
    let req = Requirements {
        catalog: catalog.clone(),
        roles: vec![Review, Implement, Verify].into_iter().map(|a| (a, profile.into())).collect(),
        evidence: vec![],
        source: "proposal".into(),
        version: 1,
        allow_revision: true,
        require_recheck: true,
    };
    let mut input = String::from("proposal");
    let mut nodes = vec![];
    for (id, action, occurrence) in [
        ("r", Review, Some(1)),
        ("v", Revise, None),
        ("c", Recheck, Some(1)),
        ("i", Implement, Some(2)),
        ("t", Verify, Some(3)),
        ("s", Summarize, None),
    ] {
        nodes.push(plan::Node {
            id: id.into(),
            action,
            occurrence,
            agent: occurrence.map(|_| profile.into()),
            dependencies: if nodes.is_empty() { vec![] } else { vec![input.clone()] },
            input,
            return_to: matches!(action, Review | Recheck).then(|| "v".into()),
        });
        input = id.into();
    }
    Workflow::new(
        plan::validate(nodes, &req).unwrap(),
        &catalog,
        "main",
        "p/m",
        "source".into(),
        "first".into(),
        limit,
    )
    .unwrap()
}

#[test]
fn planning_can_bind_a_primary_profile_without_replacing_the_parent() {
    for profile in ["main", "shiju-butler"] {
        let (workflow, machine) = setup_with_role(Some(2), profile);
        let step = workflow.next(&machine).unwrap();
        assert_eq!(step.phase, Phase::Review);
        assert_eq!(step.agent_key, profile);
        assert_eq!(workflow.bindings.last().unwrap().1, "main");
    }
}

fn launch(w: &Workflow, m: &mut Machine, id: &str, v: u64) -> Attempt {
    let a = w.next(m).unwrap();
    assert_eq!((a.step_id.as_str(), a.version), (id, v));
    m.apply(Source::Scheduler, &key(&a), Event::Start).unwrap();
    a
}

fn review(w: &mut Workflow, m: &mut Machine, id: &str, v: u64, result: ReviewResult) {
    let a = launch(w, m, id, v);
    w.advance(
        m,
        &key(&a),
        Output::Review { result, report: format!("review-{v}"), text: "findings".into() },
    )
    .unwrap();
}

fn revise(w: &mut Workflow, m: &mut Machine, v: u64, content: &str) {
    let a = launch(w, m, "v", v);
    assert_eq!(a.attempt, v);
    w.advance(
        m,
        &key(&a),
        Output::Revision {
            artifact: format!("ref-{}", v + 1),
            content: content.into(),
            notes: "address findings".into(),
        },
    )
    .unwrap();
}

#[test]
fn collab_28_pass_or_revise_then_verify() {
    for returns in 0..=2 {
        let (mut w, mut m) = setup(Some(2));
        review(
            &mut w,
            &mut m,
            "r",
            1,
            if returns == 0 { ReviewResult::Passed } else { ReviewResult::ChangesRequested },
        );
        for v in 1..=returns {
            revise(&mut w, &mut m, v, &format!("draft {}", v + 1));
            review(
                &mut w,
                &mut m,
                "c",
                v + 1,
                if v == returns { ReviewResult::Passed } else { ReviewResult::ChangesRequested },
            );
        }
        if returns == 0 {
            review(&mut w, &mut m, "c", 1, ReviewResult::Passed);
        }
        let v = returns + 1;
        let a = launch(&w, &mut m, "i", v);
        assert_eq!(w.inputs(&a, &m)["proposal"]["version"], v);
        w.advance(
            &mut m,
            &key(&a),
            Output::Execution {
                report: "message".into(),
                artifacts: vec!["patch".into()],
                text: "changed".into(),
            },
        )
        .unwrap();
        let t = launch(&w, &mut m, "t", v);
        w.advance(
            &mut m,
            &key(&t),
            Output::Verification {
                result: Verdict::Passed,
                evidence: "check".into(),
                text: "ok".into(),
            },
        )
        .unwrap();
        let s = launch(&w, &mut m, "s", v);
        assert!(m.evidence().verified);
        assert!(!m.evidence().trial_ready);
        m.apply(Source::Runtime, &key(&s), Event::Completed(Delivery::Summary("answer".into())))
            .unwrap();
        assert!(m.evidence().trial_ready);
        assert_eq!(
            m.evidence().deliveries.len(),
            5 + 2 * returns.saturating_sub(1) as usize + usize::from(returns > 0)
        );
    }
}

#[test]
fn collab_28_budget_stale_and_no_progress() {
    for content in ["first", "  ", "second"] {
        let (mut w, mut m) = setup(None);
        review(&mut w, &mut m, "r", 1, ReviewResult::ChangesRequested);
        let old = w.next(&m).unwrap();
        revise(&mut w, &mut m, 1, content);
        if content == "second" {
            let before = m.clone();
            assert!(
                w.advance(
                    &mut m,
                    &key(&old),
                    Output::Revision {
                        artifact: "stale".into(),
                        content: "late".into(),
                        notes: "late".into()
                    }
                )
                .is_err()
            );
            assert_eq!(before, m);
            review(&mut w, &mut m, "c", 2, ReviewResult::ChangesRequested);
            assert_eq!(m.error(), Some(Error::BudgetExceeded));
        }
        assert_eq!(m.status(), Status::Blocked);
        assert!(m.ready().is_empty());
    }
}

#[test]
fn collab_28_failure_cancel_and_unverified() {
    for event in [Event::Failed, Event::Unknown, Event::Completed(Delivery::Missing)] {
        let (mut w, mut m) = setup(None);
        review(&mut w, &mut m, "r", 1, ReviewResult::Passed);
        review(&mut w, &mut m, "c", 1, ReviewResult::Passed);
        let a = launch(&w, &mut m, "i", 1);
        m.apply(Source::Runtime, &key(&a), event).unwrap();
        assert!(m.ready().is_empty());
        assert!(!m.evidence().trial_ready);
    }
    let (w, mut m) = setup(None);
    launch(&w, &mut m, "r", 1);
    m.cancel();
    assert!(w.next(&m).is_err());
}

#[test]
fn collab_28_unknown_verification_does_not_unlock_summary() {
    let (mut w, mut m) = setup(None);
    review(&mut w, &mut m, "r", 1, ReviewResult::ChangesRequested);
    revise(&mut w, &mut m, 1, "second");
    review(&mut w, &mut m, "c", 2, ReviewResult::Passed);
    let a = launch(&w, &mut m, "i", 2);
    let inputs = w.inputs(&a, &m);
    assert_eq!(inputs["proposal"]["content"], "second");
    assert_eq!(inputs["handoffs"][1]["delivery"]["notes"], "address findings");
    assert_eq!(inputs["handoffs"][2]["source"]["version"], 2);
    w.advance(
        &mut m,
        &key(&a),
        Output::Execution {
            report: "delivery".into(),
            artifacts: vec!["file".into()],
            text: "implemented".into(),
        },
    )
    .unwrap();
    let t = launch(&w, &mut m, "t", 2);
    w.advance(
        &mut m,
        &key(&t),
        Output::Verification {
            result: Verdict::Unknown,
            evidence: "trace".into(),
            text: "claimed success".into(),
        },
    )
    .unwrap();
    assert_eq!(m.status(), Status::Blocked);
    assert!(!m.evidence().trial_ready);
    assert!(w.next(&m).is_err());
}

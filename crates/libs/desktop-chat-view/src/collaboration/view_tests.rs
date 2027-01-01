use super::*;
use config_ui::DesktopLocale;
use vw_api_session::{CollaborationRun, CollaborationSnapshot};

pub(super) fn sample(count: usize) -> CollaborationSnapshot {
    CollaborationSnapshot {
        run: CollaborationRun {
            parent_session_id: "session".into(),
            parent_message_id: "msg".into(),
            request_id: "request".into(),
            run_id: "run".into(),
            seq: 1,
            plan_version: 1,
            status: Status::Running,
            created_at_ms: 1,
            updated_at_ms: 2,
            finished_at_ms: None,
            summary: String::new(),
            actions: vec![Action::Stop],
            error: None,
        },
        attempts: (0..count)
            .map(|i| Attempt {
                plan: vec![],
                awaiting_approval: false,
                step_id: format!("step{i}"),
                attempt: 1,
                version: 1,
                phase: Phase::Review,
                dependencies: vec![],
                agent_key: "Astra".into(),
                requested_model: Some("requested".into()),
                actual_model: None,
                child_session_id: None,
                turn: None,
                status: Status::Queued,
                started_at_ms: None,
                finished_at_ms: None,
                summary: String::new(),
                evidence_refs: vec![],
                actions: vec![Action::ViewDetails],
                error: None,
            })
            .collect(),
    }
}

pub(super) fn graph(snapshot: CollaborationSnapshot, width: f32, expanded: bool) -> Graph {
    let mut view = CollaborationView::default();
    view.apply_snapshot(snapshot);
    Graph::build(
        &view,
        I18n::new(DesktopLocale::SimplifiedChinese),
        width,
        expanded,
        |_| Facts::default(),
        |s, w| s.lines().map(|l| (l.chars().count() as f32 * 8.0 / w).ceil().max(1.) * 18.).sum(),
    )
}

#[test]
fn collab_23_status_text_requires_reported_facts() {
    let zh = I18n::new(DesktopLocale::SimplifiedChinese);
    for (status, label) in [
        (Status::Queued, "待执行"),
        (Status::Running, "执行中"),
        (Status::Returned, "已退回"),
        (Status::Failed, "执行失败"),
        (Status::Cancelled, "已取消"),
        (Status::Succeeded, "执行结束"),
        (Status::Interrupted, "执行中断"),
        (Status::Blocked, "已阻塞"),
        (Status::Accepted, "已受理"),
    ] {
        assert!(badge(zh, status).contains(label));
    }
    for (fact, label) in [
        (Report::AwaitingApproval, "待审批"),
        (Report::Unverified, "尚未验证"),
        (Report::ReadyToTry, "可试用"),
        (Report::Verified, "验证通过"),
        (Report::Accepted, "已验收"),
    ] {
        assert!(fact.label(zh).contains(label));
        assert!(!fact.label(I18n::new(DesktopLocale::English)).contains(label));
    }
    let g = graph(sample(1), 300., false);
    assert!(g.parts.iter().all(|p| !p.label.contains("requested")
        && !p.label.contains("可试用")
        && !p.label.contains("执行结束")));
    assert!(g.parts.iter().any(|p| p.action == Some(Target::Stop)));
}

#[test]
fn collab_23_evidence_detail_and_terminal_controls() {
    let mut s = sample(2);
    s.run.status = Status::Cancelled;
    s.attempts[0].actions.clear();
    let n = &mut s.attempts[1];
    n.actual_model = Some("model-x".into());
    n.actions.push(Action::ViewEvidence);
    n.evidence_refs.push("ref".into());
    let g = graph(s, 630., false);
    assert!(g.parts.iter().all(|p| p.action != Some(Target::Stop)));
    assert!(g.hit(g.parts[0].bounds.center()).is_none());
    assert!(g.parts[1].label.contains("model-x"));
    for (i, expected) in [
        (1, Target::Details(NodeId { step: "step1".into(), attempt: 1 })),
        (2, Target::Evidence(NodeId { step: "step1".into(), attempt: 1 })),
    ] {
        assert_eq!(g.hit(g.parts[i].bounds.center()), Some(&expected));
    }
}

#[test]
fn planning_shows_the_assignments_and_only_authorized_children_offer_navigation() {
    let mut snapshot = sample(2);
    let planning = &mut snapshot.attempts[0];
    planning.phase = Phase::Plan;
    planning.status = Status::Succeeded;
    planning.plan.push(vw_api_session::CollaborationPlanStep {
        key: vw_api_session::CollaborationDependency {
            step_id: "step1".into(),
            attempt: 1,
            version: 1,
        },
        phase: Phase::Review,
        agent_key: "Astra".into(),
        dependencies: vec![],
        input: "hidden handoff".into(),
        return_to: None,
    });
    let zh = I18n::new(DesktopLocale::SimplifiedChinese);
    assert_eq!(plan_summary(zh, planning).unwrap(), "主会话规划\n1. 审查 · Astra");
    snapshot.attempts[1].child_session_id = Some("child".into());
    let denied = graph(snapshot.clone(), 300., false);
    assert!(!denied.parts[1].label.contains("打开子会话"));
    snapshot.attempts[1].actions.push(Action::OpenSession);
    let allowed = graph(snapshot, 300., false);
    assert!(allowed.parts[1].label.contains("打开子会话"));
    assert_eq!(
        allowed.hit(allowed.parts[1].bounds.center()),
        Some(&Target::Details(NodeId { step: "step1".into(), attempt: 1 }))
    );
}

#[test]
fn collab_23_focus_identity_survives_reflow_and_is_scoped() {
    let mut s = sample(2);
    let narrow = graph(s.clone(), 200., false);
    let wide = graph(s.clone(), 750., false);
    let target = narrow.parts[0].action.as_ref().unwrap();
    assert_eq!(wide.id(target), narrow.id(target));
    assert_ne!(wide.id(target), wide.id(wide.parts[1].action.as_ref().unwrap()));
    s.run.run_id = "other".into();
    assert_ne!(wide.id(target), graph(s, 750., false).id(target));
    let bounds = Rectangle::with_size(narrow.size);
    assert!(
        narrow
            .pointed(
                mouse::Cursor::Available(narrow.parts[0].bounds.center()),
                bounds,
                &Rectangle::with_size(Size::ZERO)
            )
            .is_none()
    );
}

#[test]
fn collab_42_narrow_graph_uses_gateway_facts_without_host_overrides() {
    let mut s = sample(2);
    s.attempts[0].status = Status::Returned;
    s.attempts[1].status = Status::Running;
    s.attempts[1].awaiting_approval = true;
    let g = graph(s.clone(), 220., false);
    assert!(g.parts[0].label.contains("已退回"));
    assert!(g.parts[1].label.contains("待审批"));
    assert!(g.parts.iter().any(|p| p.action == Some(Target::Stop)));
    s.run.status = Status::Succeeded;
    s.attempts[1].phase = Phase::Implement;
    s.attempts[1].status = Status::Succeeded;
    let g = graph(s, 220., false);
    assert!(g.parts.iter().any(|p| p.label.contains("尚未验证")));
    assert!(g.parts.iter().all(|p| !p.label.contains("待审批")
        && !p.label.contains("可试用")
        && p.action != Some(Target::Stop)));
}

#[test]
fn collab_42_ready_label_requires_evidence_even_with_host_report() {
    let mut s = sample(1);
    s.run.status = Status::Succeeded;
    s.attempts[0].phase = Phase::Implement;
    s.attempts[0].status = Status::Succeeded;
    let mut view = CollaborationView::default();
    view.apply_snapshot(s);
    let graph = Graph::build(
        &view,
        I18n::new(DesktopLocale::SimplifiedChinese),
        220.,
        false,
        |_| Facts { report: Some(Report::ReadyToTry), ..Default::default() },
        |_, _| 18.,
    );
    assert!(graph.parts.iter().all(|p| !p.label.contains("可试用")));
    assert!(graph.parts.iter().any(|p| p.label.contains("尚未验证")));
}

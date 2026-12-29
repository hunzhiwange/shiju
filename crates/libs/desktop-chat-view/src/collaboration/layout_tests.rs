use super::view_tests::{graph, sample};
use super::*;
use vw_api_session::CollaborationDependency;

fn dependency(i: usize) -> CollaborationDependency {
    CollaborationDependency { step_id: format!("step{i}"), attempt: 1, version: 1 }
}

#[test]
fn collab_23_wrapping_and_pinned_merge() {
    let mut s = sample(4);
    s.attempts[0].agent_key = "LongRoleWithoutSpaces".repeat(6);
    s.attempts[2].dependencies = vec![dependency(0), dependency(1)];
    s.attempts[3].dependencies = vec![CollaborationDependency { version: 2, ..dependency(2) }];
    for width in [132., 820.] {
        let g = graph(s.clone(), width, false);
        assert_eq!(g.edges.len(), 2);
        assert_eq!(g.parts[0].bounds.y == g.parts[1].bounds.y, width > 500.);
        for (i, p) in g.parts.iter().enumerate() {
            let b = p.bounds;
            assert!(b.x >= 0. && b.x + b.width <= width + 0.01 && b.y + b.height <= g.size.height);
            assert!(g.parts[..i].iter().all(|other| other.bounds.intersection(&b).is_none()));
            assert!(g.hit(Point::new(b.center_x(), b.y - 2.)).is_none());
        }
    }
}

#[test]
fn collab_23_fold_retains_retry_failure_and_summary() {
    let mut s = sample(9);
    s.attempts[0].status = Status::Returned;
    s.attempts[1].status = Status::Failed;
    s.attempts[8].step_id = "step0".into();
    s.attempts[8].attempt = 2;
    s.attempts[8].status = Status::Running;
    s.attempts[8].dependencies.push(dependency(0));
    s.run.summary = "summary".into();
    let g = graph(s.clone(), 300., false);
    assert_eq!(g.edges.len(), 1);
    assert!(g.parts.iter().any(|p| p.label.contains("summary")));
    assert!(g.parts.iter().any(|p| p.label.contains("执行失败")));
    assert!(g.parts.iter().any(|p| p.action == Some(Target::Expand(true))));
    for attempt in [1, 2] {
        assert!(
            g.parts.iter().any(
                |p| p.action == Some(Target::Details(NodeId { step: "step0".into(), attempt }))
            )
        );
    }
    let full = graph(s, 300., true);
    assert!(full.size.height > g.size.height);
    assert!(full.parts.iter().any(|p| p.action == Some(Target::Expand(false))));
}

#[test]
fn collab_23_skip_edges_do_not_cross_intermediate_cards() {
    let mut s = sample(5);
    for i in 1..5 {
        s.attempts[i].dependencies.push(dependency(i - 1));
    }
    s.attempts[2].dependencies.push(dependency(0));
    s.attempts[4].dependencies.push(dependency(0));
    for width in [220., 850.] {
        let g = graph(s.clone(), width, false);
        assert_eq!(g.edges.len(), 6);
        for edge in &g.edges {
            for segment in edge.windows(2) {
                let (a, b) = (segment[0], segment[1]);
                assert!(a.x == b.x || a.y == b.y);
                for part in &g.parts {
                    let r = part.bounds;
                    assert!(
                        a.x.max(b.x) <= r.x
                            || a.x.min(b.x) >= r.x + r.width
                            || a.y.max(b.y) <= r.y
                            || a.y.min(b.y) >= r.y + r.height
                    );
                }
            }
        }
    }
}

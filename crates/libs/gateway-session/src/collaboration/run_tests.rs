use super::run::*;
use vw_api_session::*;

fn role(key: &str) -> CollaborationAgent {
    CollaborationAgent {
        key: key.into(),
        display_name: key.into(),
        runtime: "native".into(),
        effective_model: Some("p/m".into()),
        model_source: CollaborationModelSource::Forced,
        unavailable_reason: None,
    }
}

#[test]
fn collab_19_order_repetition_and_summary_inputs() {
    let intent = CollaborationIntent {
        mode: CollaborationMode::Direct,
        body: "compare".into(),
        selection: Some(CollaborationSelection::Keys(vec!["a".into(), "b".into(), "a".into()])),
    };
    let steps = ordered(&intent, &[role("a"), role("b")], "main", "p/m").unwrap();
    assert_eq!(
        steps.iter().map(|a| a.agent_key.as_str()).collect::<Vec<_>>(),
        ["a", "b", "a", "main"]
    );
    assert_ne!(steps[0].step_id, steps[2].step_id);
    assert_eq!(steps[2].dependencies, [key(&steps[1])]);
    assert_eq!(steps[3].dependencies, steps[..3].iter().map(key).collect::<Vec<_>>());
    assert_eq!(ordered(&intent, &[role("a")], "main", "p/m"), Err(CollaborationError::Denied));
}

#[test]
fn allowed_primary_profiles_can_run_in_distinct_child_steps() {
    let intent = CollaborationIntent {
        mode: CollaborationMode::Direct,
        body: "compare".into(),
        selection: Some(CollaborationSelection::Keys(vec!["main".into(), "shiju-butler".into()])),
    };
    let mut catalog = [role("main"), role("shiju-butler")];
    let steps = ordered(&intent, &catalog, "main", "p/m").unwrap();
    assert_eq!(steps[0].phase, CollaborationPhase::Delegate);
    assert_eq!(steps[0].agent_key, "main");
    assert_eq!(steps[1].agent_key, "shiju-butler");
    assert_eq!(steps[2].phase, CollaborationPhase::Summarize);
    catalog[0].unavailable_reason = Some(CollaborationError::Denied);
    assert_eq!(ordered(&intent, &catalog, "main", "p/m"), Err(CollaborationError::Denied));
}

#[test]
fn collab_19_stale_or_empty_mentions_do_not_start() {
    let mut intent = CollaborationIntent {
        mode: CollaborationMode::Direct,
        body: "@a".into(),
        selection: Some(CollaborationSelection::Mentions(vec![CollaborationMention {
            key: "a".into(),
            label: "@a".into(),
            start: 0,
            end: 2,
        }])),
    };
    assert_eq!(ordered(&intent, &[role("a")], "main", "p/m"), Err(CollaborationError::Ambiguous));
    intent.body.push_str(" inspect");
    let mut renamed = role("a");
    renamed.display_name = "changed".into();
    assert_eq!(ordered(&intent, &[renamed], "main", "p/m"), Err(CollaborationError::StaleVersion));
    assert!(ordered(&intent, &[role("a")], "main", "p/m").is_ok());
}

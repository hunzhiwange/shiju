use std::collections::HashSet;

#[test]
fn latest_pin_snapshot_wins_and_failure_preserves_previous_pins() {
    let mut projection =
        super::SessionUiProjection::<(), ()> { pins_generation: 2, ..Default::default() };
    let pins = HashSet::from([("project".into(), "task".into())]);
    projection.apply_pins(2, Ok(pins.clone()));
    projection.apply_pins(1, Ok(HashSet::new()));
    assert_eq!(projection.pinned, pins);
    projection.apply_pins(2, Err("unavailable".into()));
    assert_eq!(projection.pinned, pins);
    projection.apply_pins(2, Ok(HashSet::new()));
    assert!(projection.pinned.is_empty());
}

#[test]
fn hover_details_cache_evicts_lru_beyond_capacity() {
    use super::HOVER_DETAILS_MAX_ENTRIES;
    use crate::session::hover_details::SessionHoverDetails;

    let mut projection = super::SessionUiProjection::<(), ()>::default();
    for idx in 0..HOVER_DETAILS_MAX_ENTRIES {
        projection.insert_hover_details(
            format!("session-{idx:03}"),
            SessionHoverDetails { primary_workspace: Some(true), agent: None },
        );
    }
    assert_eq!(projection.hover_details.len(), HOVER_DETAILS_MAX_ENTRIES);

    // Promote session-000 so session-001 is evicted next.
    projection.touch_hover_details("session-000");
    let evicted = projection.insert_hover_details(
        "session-overflow".to_string(),
        SessionHoverDetails { primary_workspace: Some(false), agent: None },
    );

    assert_eq!(evicted, vec!["session-001".to_string()]);
    assert_eq!(projection.hover_details.len(), HOVER_DETAILS_MAX_ENTRIES);
    assert!(projection.hover_details.contains_key("session-000"));
    assert!(!projection.hover_details.contains_key("session-001"));
    assert!(projection.hover_details.contains_key("session-overflow"));

    // Directly inserted untracked entries are also bounded by prune_hover_details.
    for idx in 0..5 {
        projection.hover_details.insert(format!("direct-{idx}"), SessionHoverDetails::default());
    }
    let pruned = projection.prune_hover_details();
    assert_eq!(pruned.len(), 5);
    assert_eq!(projection.hover_details.len(), HOVER_DETAILS_MAX_ENTRIES);
}

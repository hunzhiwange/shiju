use std::collections::HashSet;

use desktop_task_model::models::{
    MAX_CUSTOM_STATUS_KEY_LEN, MAX_INTERNED_CUSTOM_STATUSES, TaskStatus, try_intern_status_key_in,
};

#[test]
fn builtin_workflow_custom_statuses_resolve_without_dynamic_interning() {
    for key in ["recruiting_pool", "campaign_ideas", "support_new", "content_idea"] {
        assert_eq!(TaskStatus::parse_key(key), Some(TaskStatus::Custom(key)));
    }
}

#[test]
fn status_interner_enforces_capacity_and_key_length_bounds() {
    let mut set = HashSet::new();
    let first = try_intern_status_key_in(&mut set, "custom_alpha", 2).expect("first key fits");
    let second = try_intern_status_key_in(&mut set, "custom_beta", 2).expect("second key fits");
    assert_eq!(first, "custom_alpha");
    assert_eq!(second, "custom_beta");
    assert_eq!(try_intern_status_key_in(&mut set, "custom_alpha", 2), Some("custom_alpha"));
    assert_eq!(try_intern_status_key_in(&mut set, "custom_gamma", 2), None);
    assert_eq!(set.len(), 2);

    let overlong = "x".repeat(MAX_CUSTOM_STATUS_KEY_LEN + 1);
    assert_eq!(try_intern_status_key_in(&mut set, &overlong, MAX_INTERNED_CUSTOM_STATUSES), None);
    assert_eq!(try_intern_status_key_in(&mut set, "bad\nkey", MAX_INTERNED_CUSTOM_STATUSES), None);
    assert_eq!(TaskStatus::parse_key(&overlong), None);
    assert_eq!(TaskStatus::parse_key("bad\0key"), None);

    let empty_err = serde_json::from_str::<TaskStatus>(r#""""#).unwrap_err();
    assert!(empty_err.to_string().contains("empty task status key"));
    let overlong_json = serde_json::to_string(&overlong).expect("serialize overlong key");
    assert!(serde_json::from_str::<TaskStatus>(&overlong_json).is_err());
}

#[test]
fn unknown_short_custom_status_round_trips_and_deduplicates() {
    let status = TaskStatus::parse_key("qa_signoff_v6").expect("valid custom status");
    assert_eq!(status, TaskStatus::Custom("qa_signoff_v6"));
    let json = serde_json::to_string(&status).expect("serialize");
    assert_eq!(json, "\"qa_signoff_v6\"");
    let decoded: TaskStatus = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, status);
}

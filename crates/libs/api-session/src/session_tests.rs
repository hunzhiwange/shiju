use crate::session::{
    CreateSessionRequest, GatewaySessionCreateBody, GatewaySessionMessagePageQuery,
    GatewaySessionUiSummary, SessionMessagePageDirection, SessionMetadataDto, SessionStatus,
};
use serde_json::json;

#[test]
fn session_create_defaults_and_gateway_renames_are_stable() {
    let request: CreateSessionRequest = serde_json::from_value(json!({})).expect("valid create");
    assert_eq!(request.project_id, None);
    assert_eq!(request.metadata, SessionMetadataDto::default());

    let gateway = GatewaySessionCreateBody {
        parent_id: Some("parent-1".to_string()),
        title: Some("Title".to_string()),
    };
    assert_eq!(
        serde_json::to_value(gateway).expect("serialize"),
        json!({ "parentID": "parent-1", "title": "Title" })
    );
    assert_eq!(
        serde_json::to_value(SessionStatus::Archived).expect("serialize"),
        json!("archived")
    );
}

#[test]
fn session_message_page_query_defaults_to_bounded_older_page() {
    let query: GatewaySessionMessagePageQuery = serde_json::from_value(json!({})).unwrap();
    assert_eq!(query.limit, None);
    assert_eq!(query.direction, SessionMessagePageDirection::Older);
}

#[test]
fn session_message_page_summary_omits_heavy_payloads() {
    let value = serde_json::to_value(GatewaySessionUiSummary {
        agent_binding: None,
        full_access: None,
        id: "s1".into(),
        title: "title".into(),
        updated_ms: 7,
        message_count: 10_000,
        call_count: 2,
        last_content: Some("tail".into()),
    })
    .unwrap();
    assert!(value.get("messages").is_none());
    assert!(value.get("calls").is_none());
    assert!(value.get("steps").is_none());
}

#[test]
fn session_change_scope_preserves_legacy_query_and_selects_user_turn() {
    use crate::session::{GatewaySessionChangeDetailQuery, GatewaySessionDiffQuery, SessionChangeScope};

    for value in [json!({}), json!({"messageID": "  "})] {
        let query: GatewaySessionDiffQuery = serde_json::from_value(value).unwrap();
        assert_eq!(query.scope(), SessionChangeScope::Session);
    }
    let value = json!({"directory": "/project", "messageID": "user-1"});
    let query: GatewaySessionDiffQuery = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(&query).unwrap(), value);
    assert_eq!(query.scope(), SessionChangeScope::Turn { message_id: "user-1".into() });

    let mut detail: GatewaySessionChangeDetailQuery = serde_json::from_value(value).unwrap();
    assert_eq!(detail.query.scope(), query.scope());
    assert_eq!(detail.file_id, None);
    detail.file_id = Some("f1".into());
    let selected = json!({"directory": "/project", "messageID": "user-1", "fileID": "f1"});
    assert_eq!(serde_json::to_value(&detail).unwrap(), selected);
    assert_eq!(serde_json::from_value::<GatewaySessionChangeDetailQuery>(selected).unwrap(), detail);
}

#[test]
fn session_change_scope_empty_is_distinct_from_missing_and_partial() {
    use crate::session::{GatewaySessionChangeSummary, SessionChangeCoverage};

    for (wire, coverage) in [
        ("complete", SessionChangeCoverage::Complete),
        ("unavailable", SessionChangeCoverage::Unavailable),
        ("partial", SessionChangeCoverage::Partial),
    ] {
        let value = json!({
            "sessionID": "s1", "scope": {"kind": "session"}, "revision": 4,
            "coverage": wire, "files": []
        });
        let summary: GatewaySessionChangeSummary = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(summary.coverage, coverage);
        assert_eq!(serde_json::to_value(summary).unwrap(), value);
        for required in ["coverage", "revision", "scope"] {
            let mut invalid = value.clone();
            invalid.as_object_mut().unwrap().remove(required);
            assert!(serde_json::from_value::<GatewaySessionChangeSummary>(invalid).is_err());
        }
    }
}

#[test]
fn session_change_scope_missing_detail_is_distinct_from_empty_diff() {
    use crate::session::{GatewaySessionChangeDetails, GatewaySessionChangeSummary};

    let value = json!({
        "sessionID": "s1", "scope": {"kind": "turn", "messageID": "user-1"},
        "revision": 5, "coverage": "partial",
        "files": [
            {"fileID": "f1", "path": "b", "old_path": "a", "status": "renamed",
             "counts": {"additions": 0, "deletions": 0}, "detail_available": true},
            {"fileID": "f2", "path": "c", "status": "modified", "detail_available": false}
        ]
    });
    let summary: GatewaySessionChangeSummary = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(summary.files[0].counts.as_ref().unwrap().additions, 0);
    assert!(summary.files[1].counts.is_none());
    assert_eq!(serde_json::to_value(&summary).unwrap(), value);
    let mut detail = value;
    detail["files"][0]["unified_diff"] = json!("");
    let response: GatewaySessionChangeDetails = serde_json::from_value(detail.clone()).unwrap();
    assert_eq!(response.files[0].file, summary.files[0]);
    assert_eq!(response.files[0].unified_diff.as_deref(), Some(""));
    assert_eq!(response.files[1].unified_diff, None);
    assert_eq!(serde_json::to_value(response).unwrap(), detail);
}

#[test]
fn session_change_scope_notification_only_carries_identity_and_revision() {
    use crate::session::SessionChangeUpdated;

    let value = json!({"sessionID": "s1", "messageID": "user-1", "revision": 6});
    let update: SessionChangeUpdated = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(update.revision, 6);
    assert_eq!(serde_json::to_value(update).unwrap(), value);
}

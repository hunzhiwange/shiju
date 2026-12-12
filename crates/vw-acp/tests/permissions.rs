use agent_client_protocol::RequestPermissionRequest;
use serde_json::json;
use vw_acp::{
    NonInteractivePermissionPolicy, PermissionDecision, PermissionMode,
    classify_permission_decision, permission_mode_satisfies, resolve_permission_request,
};

fn sample_request(kind: Option<&str>) -> RequestPermissionRequest {
    let mut tool_call = json!({
        "toolCallId": "tool-1",
        "title": "read: config file",
    });
    if let Some(kind) = kind {
        tool_call["kind"] = json!(kind);
    }

    serde_json::from_value(json!({
        "sessionId": "session-1",
        "toolCall": tool_call,
        "options": [
            {
                "optionId": "allow-once",
                "kind": "allow_once",
                "name": "Allow once"
            },
            {
                "optionId": "reject-once",
                "kind": "reject_once",
                "name": "Reject once"
            }
        ]
    }))
    .unwrap()
}

#[test]
fn permission_mode_satisfies_matches_expected_ordering() {
    assert!(permission_mode_satisfies(PermissionMode::ApproveAll, PermissionMode::ApproveReads));
    assert!(permission_mode_satisfies(PermissionMode::ApproveReads, PermissionMode::DenyAll));
    assert!(!permission_mode_satisfies(PermissionMode::DenyAll, PermissionMode::ApproveReads));
}

#[test]
fn resolve_permission_request_auto_approves_reads() {
    let response = resolve_permission_request(
        &sample_request(Some("read")),
        PermissionMode::ApproveReads,
        Some(NonInteractivePermissionPolicy::Deny),
    )
    .unwrap();

    let value = serde_json::to_value(&response).unwrap();
    assert_eq!(value["outcome"]["outcome"], json!("selected"));
    assert_eq!(value["outcome"]["optionId"], json!("allow-once"));
}

#[test]
fn resolve_permission_request_denies_when_non_interactive_and_policy_denies() {
    let response = resolve_permission_request(
        &sample_request(Some("edit")),
        PermissionMode::ApproveReads,
        Some(NonInteractivePermissionPolicy::Deny),
    )
    .unwrap();

    let value = serde_json::to_value(&response).unwrap();
    assert_eq!(value["outcome"]["outcome"], json!("selected"));
    assert_eq!(value["outcome"]["optionId"], json!("reject-once"));
}

#[test]
fn classify_permission_decision_recognizes_selected_allow_option() {
    let request = sample_request(Some("edit"));
    let response = serde_json::from_value(json!({
        "outcome": {
            "outcome": "selected",
            "optionId": "allow-once"
        }
    }))
    .unwrap();

    assert_eq!(classify_permission_decision(&request, &response), PermissionDecision::Approved);
}

use serde_json::json;
use vw_acp::{assert_persisted_key_policy, find_persisted_key_policy_violations};

#[test]
fn persisted_key_policy_allows_zed_tags_and_skipped_paths() {
    let value = json!({
        "messages": {
            "Agent": {
                "content": {
                    "ToolUse": {
                        "input": {
                            "camelCaseAllowed": true
                        }
                    }
                },
                "tool_results": {
                    "tool-1": {
                        "result": {
                            "camelCaseAllowed": true
                        }
                    }
                }
            }
        },
        "request_token_usage": {
            "inputTokens": 12,
            "outputTokens": 8
        },
        "agent_capabilities": {
            "mixedCaseCapability": true
        },
        "vwacp": {
            "config_options": {
                "mixedCaseOption": true
            }
        }
    });

    assert!(find_persisted_key_policy_violations(&value).is_empty());
    assert!(assert_persisted_key_policy(&value).is_ok());
}

#[test]
fn persisted_key_policy_reports_non_snake_case_paths() {
    let value = json!({
        "badKey": true,
        "messages": {
            "Agent": {
                "badField": true
            }
        }
    });

    assert_eq!(
        find_persisted_key_policy_violations(&value),
        vec!["badKey".to_string(), "messages.Agent.badField".to_string()]
    );
}

#[test]
fn assert_persisted_key_policy_returns_joined_error_message() {
    let error = assert_persisted_key_policy(&json!({
        "badKey": true,
        "nested_value": {
            "badField": true
        }
    }))
    .unwrap_err();

    assert_eq!(
        error.to_string(),
        "Persisted key policy violation (expected snake_case keys): badKey, nested_value.badField"
    );
}

use serde_json::json;
use vw_acp::{extract_acp_error, format_unknown_error_message, is_acp_resource_not_found_error};

#[test]
fn extract_acp_error_finds_nested_error_payload() {
    let error = json!({
        "error": {
            "cause": {
                "acp": {
                    "code": -32002,
                    "message": "Session \"abc-123\" not found",
                    "data": {
                        "sessionId": "abc-123"
                    }
                }
            }
        }
    });

    let payload = extract_acp_error(&error).unwrap();

    assert_eq!(payload.code, -32002);
    assert_eq!(payload.message, "Session \"abc-123\" not found");
    assert_eq!(payload.data, Some(json!({ "sessionId": "abc-123" })));
}

#[test]
fn is_acp_resource_not_found_error_matches_code_and_message_hints() {
    let coded_error = json!({
        "error": {
            "code": -32001,
            "message": "resource_not_found"
        }
    });
    let hinted_error = json!({
        "message": "wrapper",
        "data": {
            "cause": {
                "detail": "Unknown session"
            }
        }
    });
    let text_error = json!("Session abc-123 not found");

    assert!(is_acp_resource_not_found_error(&coded_error));
    assert!(is_acp_resource_not_found_error(&hinted_error));
    assert!(is_acp_resource_not_found_error(&text_error));
}

#[test]
fn format_unknown_error_message_prefers_message_field() {
    let with_message = json!({
        "message": "permission denied"
    });
    let without_message = json!({
        "status": "failed"
    });

    assert_eq!(format_unknown_error_message(&with_message), "permission denied");
    assert_eq!(format_unknown_error_message(&without_message), "{\"status\":\"failed\"}");
}

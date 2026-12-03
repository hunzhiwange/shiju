use super::diagnostic_stage;
use serde_json::json;

#[test]
fn startup_diagnostics_distinguish_each_request_and_successful_response() {
    for (method, expected) in [
        ("initialize", "initialize_request"),
        ("session/new", "session_new_request"),
        ("session/prompt", "session_prompt_request"),
    ] {
        assert_eq!(diagnostic_stage(&json!({"method": method})), Some(expected));
    }
    for (result, expected) in [
        (json!({"protocolVersion": 1}), "initialize_response"),
        (json!({"sessionId": "private-session"}), "session_response"),
        (json!({"stopReason": "end_turn"}), "session_prompt_response"),
    ] {
        assert_eq!(diagnostic_stage(&json!({"result": result})), Some(expected));
    }
}

#[test]
fn diagnostics_never_copy_untrusted_protocol_values_into_their_labels() {
    let private = "untrusted-method-or-bearer-value";
    assert_eq!(diagnostic_stage(&json!({"method": private, "params": private})), None);
    assert_eq!(
        diagnostic_stage(&json!({"id": private, "error": {"message": private}})),
        Some("error_response")
    );
    assert_eq!(
        diagnostic_stage(&json!({"result": {"sessionId": private}})),
        Some("session_response")
    );
    assert_eq!(diagnostic_stage(&json!({"result": private})), None);
}

#[test]
fn unrelated_methods_and_empty_acknowledgements_have_no_startup_diagnostic() {
    assert_eq!(diagnostic_stage(&json!({"method": "session/set_mode"})), None);
    assert_eq!(diagnostic_stage(&json!({"result": {}})), None);
}

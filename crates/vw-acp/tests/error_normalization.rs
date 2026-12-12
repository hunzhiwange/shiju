use serde_json::json;
use vw_acp::{
    NormalizeOutputErrorOptions, OutputErrorCode, OutputErrorOrigin,
    exit_code_for_output_error_code, is_acp_query_closed_before_response_error,
    is_retryable_prompt_error, normalize_output_error,
};

#[test]
fn normalize_output_error_prefers_embedded_metadata() {
    let error = json!({
        "name": "TimeoutError",
        "message": "request timed out",
        "outputCode": "NO_SESSION",
        "detailCode": "FROM_META",
        "origin": "queue",
        "retryable": true,
        "acp": {
            "code": -32000,
            "message": "authentication required",
            "data": {
                "authRequired": true
            }
        }
    });

    let normalized = normalize_output_error(
        &error,
        NormalizeOutputErrorOptions {
            default_code: Some(OutputErrorCode::Runtime),
            detail_code: Some("FROM_OPTIONS".to_string()),
            origin: Some(OutputErrorOrigin::Runtime),
            retryable: Some(false),
            acp: None,
        },
    );

    assert_eq!(normalized.code, OutputErrorCode::NoSession);
    assert_eq!(normalized.message, "request timed out");
    assert_eq!(normalized.detail_code.as_deref(), Some("FROM_META"));
    assert_eq!(normalized.origin, Some(OutputErrorOrigin::Queue));
    assert_eq!(normalized.retryable, Some(true));
    assert_eq!(normalized.acp.as_ref().map(|payload| payload.code), Some(-32000));
}

#[test]
fn normalize_output_error_adds_auth_required_detail_from_acp_payload() {
    let error = json!({
        "message": "authorization required",
        "acp": {
            "code": -32000,
            "message": "authorization required",
            "data": {
                "methodId": "oauth"
            }
        }
    });

    let normalized = normalize_output_error(&error, NormalizeOutputErrorOptions::default());

    assert_eq!(normalized.code, OutputErrorCode::Runtime);
    assert_eq!(normalized.detail_code.as_deref(), Some("AUTH_REQUIRED"));
    assert_eq!(normalized.acp.as_ref().map(|payload| payload.code), Some(-32000));
}

#[test]
fn query_closed_before_response_detection_matches_acp_details() {
    let error = json!({
        "error": {
            "code": -32603,
            "message": "internal error",
            "data": {
                "details": "Query closed before response received from agent"
            }
        }
    });

    assert!(is_acp_query_closed_before_response_error(&error));
}

#[test]
fn retryable_prompt_error_only_accepts_transient_acp_failures() {
    let retryable_error = json!({
        "error": {
            "code": -32603,
            "message": "internal error"
        }
    });
    let invalid_params_error = json!({
        "error": {
            "code": -32602,
            "message": "invalid params"
        }
    });
    let no_session_error = json!({
        "error": {
            "code": -32002,
            "message": "Session \"abc-123\" not found"
        }
    });
    let auth_required_error = json!({
        "acp": {
            "code": -32000,
            "message": "token required",
            "data": {
                "methods": ["oauth"]
            }
        }
    });

    assert!(is_retryable_prompt_error(&retryable_error));
    assert!(!is_retryable_prompt_error(&invalid_params_error));
    assert!(!is_retryable_prompt_error(&no_session_error));
    assert!(!is_retryable_prompt_error(&auth_required_error));
}

#[test]
fn exit_code_mapping_matches_output_code() {
    assert_eq!(exit_code_for_output_error_code(OutputErrorCode::Runtime), 1);
    assert_eq!(exit_code_for_output_error_code(OutputErrorCode::Usage), 2);
    assert_eq!(exit_code_for_output_error_code(OutputErrorCode::Timeout), 3);
    assert_eq!(exit_code_for_output_error_code(OutputErrorCode::NoSession), 4);
    assert_eq!(exit_code_for_output_error_code(OutputErrorCode::PermissionDenied), 5);
    assert_eq!(exit_code_for_output_error_code(OutputErrorCode::PermissionPromptUnavailable), 5);
}

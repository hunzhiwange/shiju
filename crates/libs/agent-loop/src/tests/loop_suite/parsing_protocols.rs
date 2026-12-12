use crate::parsing::{detect_tool_call_parse_issue, parse_tool_calls};

#[test]
fn parse_tool_calls_handles_empty_tool_calls_array() {
    let response = r#"{"content": "Hello", "tool_calls": []}"#;

    let (text, calls) = parse_tool_calls(response);

    assert!(text.contains("Hello"));
    assert!(calls.is_empty());
}

#[test]
fn detect_tool_call_parse_issue_flags_malformed_payloads() {
    let response = ":UIButtonType{\"name\":\"bash\",\"arguments\":{\"command\":\"pwd\"}✁";

    let issue = detect_tool_call_parse_issue(response, &[]);

    assert!(issue.is_some(), "malformed tool payload should be flagged for diagnostics");
}

#[test]
fn detect_tool_call_parse_issue_ignores_normal_text() {
    let issue = detect_tool_call_parse_issue("Thanks, done.", &[]);

    assert!(issue.is_none());
}

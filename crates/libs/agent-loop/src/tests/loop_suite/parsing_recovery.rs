use crate::parsing::json::{parse_arguments_value, parse_tool_call_value};

#[test]
fn parse_arguments_value_handles_null() {
    let value = serde_json::json!(null);
    let result = parse_arguments_value(Some(&value));
    assert!(result.is_null());
}

#[test]
fn parse_tool_calls_handles_whitespace_only_name() {
    let value = serde_json::json!({"function": {"name": "   ", "arguments": {}}});
    let result = parse_tool_call_value(&value);
    assert!(result.is_none());
}

#[test]
fn parse_tool_calls_handles_empty_string_arguments() {
    let value = serde_json::json!({"name": "test", "arguments": ""});
    let result = parse_tool_call_value(&value);
    assert!(result.is_some());
    assert_eq!(result.unwrap().name, "test");
}

#[test]
fn parse_arguments_value_handles_invalid_json_string() {
    let value = serde_json::Value::String("not valid json".to_string());
    let result = parse_arguments_value(Some(&value));
    assert!(result.is_object());
    assert!(result.as_object().unwrap().is_empty());
}

#[test]
fn parse_arguments_value_handles_none() {
    let result = parse_arguments_value(None);
    assert!(result.is_object());
    assert!(result.as_object().unwrap().is_empty());
}

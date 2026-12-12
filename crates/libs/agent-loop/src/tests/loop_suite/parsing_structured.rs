use crate::parsing::parse_structured_tool_calls;
use crate::parsing::json::parse_tool_calls_from_json_value;
use model_types::ToolCall;

#[test]
fn parse_tool_calls_from_json_value_handles_empty_array() {
    let value = serde_json::json!({"tool_calls": []});
    let result = parse_tool_calls_from_json_value(&value);

    assert!(result.is_empty());
}

#[test]
fn parse_tool_calls_from_json_value_handles_missing_tool_calls() {
    let value = serde_json::json!({"name": "test", "arguments": {}});
    let result = parse_tool_calls_from_json_value(&value);

    assert_eq!(result.len(), 1);
}

#[test]
fn parse_tool_calls_from_json_value_handles_top_level_array() {
    let value = serde_json::json!([
        {"name": "tool_a", "arguments": {}},
        {"name": "tool_b", "arguments": {}}
    ]);
    let result = parse_tool_calls_from_json_value(&value);

    assert_eq!(result.len(), 2);
}

#[test]
fn parse_structured_tool_calls_recovers_bash_command_from_string_payload() {
    let calls = vec![ToolCall {
        kind: Default::default(),
        namespace: None,
        id: "call_1".to_string(),
        name: "bash".to_string(),
        arguments: "ls -la".to_string(),
    }];

    let parsed = parse_structured_tool_calls(&calls);

    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].name, "bash");

    let command = parsed[0].arguments.get("command").and_then(|v| v.as_str());

    assert_eq!(command, Some("ls -la"));
}

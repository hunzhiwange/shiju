use crate::parsing::json::parse_tool_call_value;

#[test]
fn parse_tool_call_value_handles_missing_name_field() {
    let value = serde_json::json!({"function": {"arguments": {}}});
    let result = parse_tool_call_value(&value);
    assert!(result.is_none());
}

#[test]
fn parse_tool_call_value_handles_top_level_name() {
    let value = serde_json::json!({"name": "test_tool", "arguments": {}});
    let result = parse_tool_call_value(&value);
    assert!(result.is_some());
    assert_eq!(result.unwrap().name, "test_tool");
}

#[test]
fn parse_tool_call_value_accepts_top_level_parameters_alias() {
    let value = serde_json::json!({
        "name": "schedule",
        "parameters": {"action": "create", "message": "test"}
    });
    let result = parse_tool_call_value(&value).expect("tool call should parse");
    assert_eq!(result.name, "schedule");
    assert_eq!(result.arguments.get("action").and_then(|v| v.as_str()), Some("create"));
}

#[test]
fn parse_tool_call_value_accepts_function_parameters_alias() {
    let value = serde_json::json!({
        "function": {
            "name": "bash",
            "parameters": {"command": "date"}
        }
    });
    let result = parse_tool_call_value(&value).expect("tool call should parse");
    assert_eq!(result.name, "bash");
    assert_eq!(result.arguments.get("command").and_then(|v| v.as_str()), Some("date"));
}

#[test]
fn parse_tool_call_value_recovers_bash_command_from_raw_string_arguments() {
    let value = serde_json::json!({
        "name": "bash",
        "arguments": "uname -a"
    });
    let result = parse_tool_call_value(&value).expect("tool call should parse");
    assert_eq!(result.name, "bash");
    assert_eq!(result.arguments.get("command").and_then(|v| v.as_str()), Some("uname -a"));
}

#[test]
fn parse_tool_call_value_recovers_bash_command_from_cmd_alias() {
    let value = serde_json::json!({
        "function": {
            "name": "bash",
            "arguments": {"cmd": "pwd"}
        }
    });
    let result = parse_tool_call_value(&value).expect("tool call should parse");
    assert_eq!(result.name, "bash");
    assert_eq!(result.arguments.get("command").and_then(|v| v.as_str()), Some("pwd"));
}

#[test]
fn parse_tool_call_value_preserves_tool_call_id_aliases() {
    let value = serde_json::json!({
        "call_id": "legacy_1",
        "function": {
            "name": "bash",
            "arguments": {"command": "date"}
        }
    });
    let result = parse_tool_call_value(&value).expect("tool call should parse");
    assert_eq!(result.tool_call_id.as_deref(), Some("legacy_1"));
}

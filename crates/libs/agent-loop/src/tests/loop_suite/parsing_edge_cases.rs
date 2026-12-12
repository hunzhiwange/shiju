use crate::parsing::parse_tool_calls;

#[test]
fn parse_tool_calls_empty_input_returns_empty() {
    let (text, calls) = parse_tool_calls("");
    assert!(calls.is_empty(), "empty input should produce no tool calls");
    assert!(text.is_empty(), "empty input should produce no text");
}

#[test]
fn parse_tool_calls_whitespace_only_returns_empty_calls() {
    let (text, calls) = parse_tool_calls("   \n\t  ");
    assert!(calls.is_empty());
    assert!(text.is_empty() || text.trim().is_empty());
}

#[test]
fn parse_tool_calls_nested_xml_tags_handled() {
    let response =
        r#"<tool_call<tool_call{"name":"echo","arguments":{"msg":"hi"}}</tool_call</tool_call>"#;
    let (_text, calls) = parse_tool_calls(response);
    assert!(!calls.is_empty(), "nested XML tags should still yield at least one tool call");
}

#[test]
fn parse_tool_calls_truncated_json_no_panic() {
    let response = r#"<tool_call{"name":"shell","arguments":{"command":"ls"</tool_call>"#;
    let (_text, _calls) = parse_tool_calls(response);
}

#[test]
fn parse_tool_calls_empty_json_object_in_tag() {
    let response = "<tool_call{}</tool_call>";
    let (_text, calls) = parse_tool_calls(response);
    assert!(calls.is_empty(), "empty JSON object should not produce a tool call");
}

#[test]
fn parse_tool_calls_closing_tag_only_returns_text() {
    let response = "Some text </tool_call> more text";
    let (text, calls) = parse_tool_calls(response);
    assert!(calls.is_empty(), "closing tag only should not produce calls");
    assert!(!text.is_empty(), "text around orphaned closing tag should be preserved");
}

#[test]
fn parse_tool_calls_very_large_arguments_no_panic() {
    let large_arg = "x".repeat(100_000);
    let response = format!(
        r#"<tool_call{{"name":"echo","arguments":{{"message":"{}"}}}}</tool_call>"#,
        large_arg
    );
    let (_text, calls) = parse_tool_calls(&response);
    assert_eq!(calls.len(), 1, "large arguments should still parse");
    assert_eq!(calls[0].name, "echo");
}

#[test]
fn parse_tool_calls_special_characters_in_arguments() {
    let response = r#"<tool_call{"name":"echo","arguments":{"message":"hello \"world\" <>&'\n\t"}}</tool_call>"#;
    let (_text, calls) = parse_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "echo");
}

#[test]
fn parse_tool_calls_text_with_embedded_json_not_extracted() {
    let response = r#"Here is some data: {"name":"echo","arguments":{"message":"hi"}} end."#;
    let (_text, calls) = parse_tool_calls(response);
    assert!(calls.is_empty(), "raw JSON in text without tags should not be extracted");
}

#[test]
fn parse_tool_calls_multiple_formats_mixed() {
    let response = r#"I'll help you with that.

<tool_call>
{"name":"bash","arguments":{"command":"echo hello"}}
</tool_call>

Let me check the result."#;
    let (text, calls) = parse_tool_calls(response);
    assert_eq!(calls.len(), 1, "should extract one tool call from mixed content");
    assert_eq!(calls[0].name, "shell");
    assert!(text.contains("help you"), "text before tool call should be preserved");
}

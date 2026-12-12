use crate::parsing::parse_tool_calls;
use crate::parsing::tool_call_formats::{parse_glm_shortened_body, parse_glm_style_tool_calls};

#[test]
fn parse_glm_style_browser_open_url() {
    let response = "browser_open/url>https://example.com";
    let calls = parse_glm_style_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "shell");
    assert!(calls[0].1["command"].as_str().unwrap().contains("curl"));
    assert!(calls[0].1["command"].as_str().unwrap().contains("example.com"));
}

#[test]
fn parse_glm_style_bash_command() {
    let response = "bash/command>ls -la";
    let calls = parse_glm_style_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "shell");
    assert_eq!(calls[0].1["command"], "ls -la");
}

#[test]
fn parse_glm_style_http_request() {
    let response = "http_request/url>https://api.example.com/data";
    let calls = parse_glm_style_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "http_request");
    assert_eq!(calls[0].1["url"], "https://api.example.com/data");
    assert_eq!(calls[0].1["method"], "GET");
}

#[test]
fn parse_glm_style_plain_url() {
    let response = "https://example.com/api";
    let calls = parse_glm_style_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "shell");
    assert!(calls[0].1["command"].as_str().unwrap().contains("curl"));
}

#[test]
fn parse_glm_style_json_args() {
    let response = r#"bash/{"command": "echo hello"}"#;
    let calls = parse_glm_style_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "shell");
    assert_eq!(calls[0].1["command"], "echo hello");
}

#[test]
fn parse_glm_style_multiple_calls() {
    let response = r#"bash/command>ls
browser_open/url>https://example.com"#;
    let calls = parse_glm_style_tool_calls(response);
    assert_eq!(calls.len(), 2);
}

#[test]
fn parse_glm_style_tool_call_integration() {
    let response = "Checking...\nbrowser_open/url>https://example.com\nDone";
    let (text, calls) = parse_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert!(text.contains("Checking"));
    assert!(text.contains("Done"));
}

#[test]
fn parse_glm_style_rejects_non_http_url_param() {
    let response = "browser_open/url>javascript:alert(1)";
    let calls = parse_glm_style_tool_calls(response);
    assert!(calls.is_empty());
}

#[test]
fn parse_tool_calls_cross_alias_close_tag_with_json() {
    let input = r#"<tool_call>{"name": "bash", "arguments": {"command": "ls"}}</invoke>"#;
    let (text, calls) = parse_tool_calls(input);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments["command"], "ls");
    assert!(text.is_empty());
}

#[test]
fn parse_tool_calls_cross_alias_close_tag_with_glm_shortened() {
    let input = "<tool_call>Bash>uname -a</invoke>";
    let (text, calls) = parse_tool_calls(input);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments["command"], "uname -a");
    assert!(text.is_empty());
}

#[test]
fn parse_tool_calls_glm_shortened_body_in_matched_tags() {
    let input = "<tool_call>Bash>pwdCTIONS";
    let (text, calls) = parse_tool_calls(input);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments["command"], "pwd");
    assert!(text.is_empty());
}

#[test]
fn parse_tool_calls_glm_yaml_style_in_tags() {
    let input = "<tool_call>Bash>\ncommand: date\napproved: true</invoke>";
    let (text, calls) = parse_tool_calls(input);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments["command"], "date");
    assert_eq!(calls[0].arguments["approved"], true);
    assert!(text.is_empty());
}

#[test]
fn parse_tool_calls_attribute_style_in_tags() {
    let input = r#"<tool_call>Bash command="date" />CTIONS"#;
    let (text, calls) = parse_tool_calls(input);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments["command"], "date");
    assert!(text.is_empty());
}

#[test]
fn parse_tool_calls_file_read_shortened_in_cross_alias() {
    let input = r#"<tool_call>file_read path=".env" /></invoke>"#;
    let (text, calls) = parse_tool_calls(input);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "file_read");
    assert_eq!(calls[0].arguments["path"], ".env");
    assert!(text.is_empty());
}

#[test]
fn parse_tool_calls_unclosed_glm_shortened_no_close_tag() {
    let input = "<tool_call>Bash>ls -la";
    let (text, calls) = parse_tool_calls(input);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments["command"], "ls -la");
    assert!(text.is_empty());
}

#[test]
fn parse_tool_calls_text_before_cross_alias() {
    let input = "Let me check that.\n<tool_call>bash>uname -a</invoke>\nDone.";
    let (text, calls) = parse_tool_calls(input);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments["command"], "uname -a");
    assert!(text.contains("Let me check that."));
    assert!(text.contains("Done."));
}

#[test]
fn parse_glm_shortened_body_url_to_curl() {
    let call = parse_glm_shortened_body("bash>https://example.com/api").unwrap();
    assert_eq!(call.name, "shell");
    let cmd = call.arguments["command"].as_str().unwrap();
    assert!(cmd.contains("curl"));
    assert!(cmd.contains("example.com"));
}

#[test]
fn parse_glm_shortened_body_browser_open_maps_to_shell_command() {
    let call = parse_glm_shortened_body("browser_open>https://example.com").unwrap();
    assert_eq!(call.name, "shell");
    let cmd = call.arguments["command"].as_str().unwrap();
    assert!(cmd.contains("curl"));
    assert!(cmd.contains("example.com"));
}

#[test]
fn parse_glm_shortened_body_memory_recall() {
    let call = parse_glm_shortened_body("memory_recall>recent meetings").unwrap();
    assert_eq!(call.name, "memory_recall");
    assert_eq!(call.arguments["query"], "recent meetings");
}

#[test]
fn parse_glm_shortened_body_function_style_alias_maps_to_message_send() {
    let call = parse_glm_shortened_body(r#"sendmessage(channel="alerts", message="hi")"#).unwrap();
    assert_eq!(call.name, "message_send");
    assert_eq!(call.arguments["channel"], "alerts");
    assert_eq!(call.arguments["message"], "hi");
}

#[test]
fn parse_glm_shortened_body_rejects_empty() {
    assert!(parse_glm_shortened_body("").is_none());
    assert!(parse_glm_shortened_body("   ").is_none());
}

#[test]
fn parse_glm_shortened_body_rejects_invalid_tool_name() {
    assert!(parse_glm_shortened_body("not-a-tool>value").is_none());
    assert!(parse_glm_shortened_body("tool name>value").is_none());
}

use crate::parsing::parse_tool_calls;
use crate::parsing::tool_call_formats::parse_perl_style_tool_calls;

#[test]
fn parse_tool_calls_extracts_single_call() {
    let response = r#"Let me check that.
<tool_call>
{"name": "bash", "arguments": {"command": "ls -la"}}
</tool_call>"#;

    let (text, calls) = parse_tool_calls(response);
    assert_eq!(text, "Let me check that.");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "ls -la");
}

#[test]
fn parse_tool_calls_extracts_multiple_calls() {
    let response = r#"<tool_call>
{"name": "file_read", "arguments": {"path": "a.txt"}}
</tool_call>
<tool_call>
{"name": "file_read", "arguments": {"path": "b.txt"}}
</tool_call>"#;

    let (_, calls) = parse_tool_calls(response);
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].name, "file_read");
    assert_eq!(calls[1].name, "file_read");
}

#[test]
fn parse_tool_calls_returns_text_only_when_no_calls() {
    let response = "Just a normal response with no tools.";
    let (text, calls) = parse_tool_calls(response);
    assert_eq!(text, "Just a normal response with no tools.");
    assert!(calls.is_empty());
}

#[test]
fn parse_tool_calls_handles_malformed_json() {
    let response = r#"<tool_call>
not valid json
</tool_call>
Some text after."#;

    let (text, calls) = parse_tool_calls(response);
    assert!(calls.is_empty());
    assert!(text.contains("Some text after."));
}

#[test]
fn parse_tool_calls_text_before_and_after() {
    let response = r#"Before text.
<tool_call>
{"name": "bash", "arguments": {"command": "echo hi"}}
</tool_call>
After text."#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.contains("Before text."));
    assert!(text.contains("After text."));
    assert_eq!(calls.len(), 1);
}

#[test]
fn parse_tool_calls_handles_openai_format() {
    let response = r#"{"content": "Let me check that for you.", "tool_calls": [{"type": "function", "function": {"name": "bash", "arguments": "{\"command\": \"ls -la\"}"}}]}"#;

    let (text, calls) = parse_tool_calls(response);
    assert_eq!(text, "Let me check that for you.");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "ls -la");
}

#[test]
fn parse_tool_calls_handles_openai_format_multiple_calls() {
    let response = r#"{"tool_calls": [{"type": "function", "function": {"name": "file_read", "arguments": "{\"path\": \"a.txt\"}"}}, {"type": "function", "function": {"name": "file_read", "arguments": "{\"path\": \"b.txt\"}"}}]}"#;

    let (_, calls) = parse_tool_calls(response);
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].name, "file_read");
    assert_eq!(calls[1].name, "file_read");
}

#[test]
fn parse_tool_calls_openai_format_without_content() {
    let response = r#"{"tool_calls": [{"type": "function", "function": {"name": "memory_recall", "arguments": "{}"}}]}"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "memory_recall");
}

#[test]
fn parse_tool_calls_handles_openai_message_wrapper_with_content() {
    let response = r#"{
        "message": {
            "role": "assistant",
            "content": "OK<think>plan</think>\nI will call a tool.",
            "tool_calls": [
                {
                    "id": "chatcmpl-tool-a18c01b8849eb05d",
                    "type": "function",
                    "function": {
                                "name": "bash",
                        "arguments": "{\"command\": \"ls -la\"}"
                    }
                }
            ]
        },
        "finish_reason": "tool_calls"
    }"#;

    let (text, calls) = parse_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "ls -la");
    assert!(text.contains("I will call a tool."));
}

#[test]
fn parse_tool_calls_handles_openai_choices_message_wrapper() {
    let response = r#"{
        "id": "chatcmpl-123",
        "choices": [
            {
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": "Checking now.",
                    "tool_calls": [
                        {
                            "id": "call_1",
                            "type": "function",
                            "function": {
                                "name": "bash",
                                "arguments": "{\"command\":\"pwd\"}"
                            }
                        }
                    ]
                },
                "finish_reason": "tool_calls"
            }
        ]
    }"#;

    let (text, calls) = parse_tool_calls(response);
    assert_eq!(text, "Checking now.");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "pwd");
    assert_eq!(calls[0].tool_call_id.as_deref(), Some("call_1"));
}

#[test]
fn parse_tool_calls_preserves_openai_tool_call_ids() {
    let response = r#"{"tool_calls":[{"id":"call_42","function":{"name":"bash","arguments":"{\"command\":\"pwd\"}"}}]}"#;
    let (_, calls) = parse_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].tool_call_id.as_deref(), Some("call_42"));
}

#[test]
fn parse_tool_calls_handles_markdown_json_inside_tool_call_tag() {
    let response = r#"<tool_call>
```json
{"name": "file_write", "arguments": {"path": "test.py", "content": "print('ok')"}}
```
</tool_call>"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "file_write");
    assert_eq!(calls[0].arguments.get("path").unwrap().as_str().unwrap(), "test.py");
}

#[test]
fn parse_tool_calls_handles_noisy_tool_call_tag_body() {
    let response = r#"<tool_call>
I will now call the tool with this payload:
{"name": "bash", "arguments": {"command": "pwd"}}
</tool_call>"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "pwd");
}

#[test]
fn parse_tool_calls_handles_tool_call_inline_attributes_with_send_message_alias() {
    let response = r#"<tool_call>send_message channel="user_channel" message="Hello! How can I assist you today?"></tool_call>"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "message_send");
    assert_eq!(calls[0].arguments.get("channel").unwrap().as_str().unwrap(), "user_channel");
    assert_eq!(
        calls[0].arguments.get("message").unwrap().as_str().unwrap(),
        "Hello! How can I assist you today?"
    );
}

#[test]
fn parse_tool_calls_handles_tool_call_function_style_arguments() {
    let response = r#"<tool_call> message_send(channel="general", message="test")></tool_call>"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "message_send");
    assert_eq!(calls[0].arguments.get("channel").unwrap().as_str().unwrap(), "general");
    assert_eq!(calls[0].arguments.get("message").unwrap().as_str().unwrap(), "test");
}

#[test]
fn parse_tool_calls_handles_xml_nested_tool_payload() {
    let response = r#"<tool_call>
<memory_recall>
<query>project roadmap</query>
</memory_recall>
</tool_call>"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "memory_recall");
    assert_eq!(calls[0].arguments.get("query").unwrap().as_str().unwrap(), "project roadmap");
}

#[test]
fn parse_tool_calls_ignores_xml_thinking_wrapper() {
    let response = r#"<tool_call>
<thinking>Need to inspect memory first</thinking>
<memory_recall>
<query>recent deploy notes</query>
</memory_recall>
</tool_call>"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "memory_recall");
    assert_eq!(calls[0].arguments.get("query").unwrap().as_str().unwrap(), "recent deploy notes");
}

#[test]
fn parse_tool_calls_handles_xml_with_json_arguments() {
    let response = r#"<tool_call>
<bash>{"command":"pwd"}</bash>
</tool_call>"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "pwd");
}

#[test]
fn parse_tool_calls_handles_markdown_tool_call_fence() {
    let response = r#"I'll check that.
```tool_call
{"name": "bash", "arguments": {"command": "pwd"}}
```
Done."#;

    let (text, calls) = parse_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "pwd");
    assert!(text.contains("I'll check that."));
    assert!(text.contains("Done."));
    assert!(!text.contains("```tool_call"));
}

#[test]
fn parse_tool_calls_handles_markdown_tool_call_hybrid_close_tag() {
    let response = r#"Preface
```tool-call
{"name": "bash", "arguments": {"command": "date"}}
</tool_call>
Tail"#;

    let (text, calls) = parse_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "date");
    assert!(text.contains("Preface"));
    assert!(text.contains("Tail"));
    assert!(!text.contains("```tool-call"));
}

#[test]
fn parse_tool_calls_handles_markdown_invoke_fence() {
    let response = r#"Checking.
```invoke
{"name": "bash", "arguments": {"command": "date"}}
```
Done."#;

    let (text, calls) = parse_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "date");
    assert!(text.contains("Checking."));
    assert!(text.contains("Done."));
}

#[test]
fn parse_tool_calls_handles_tool_name_fence_format() {
    let response = r#"I'll write a test file.
```tool file_write
{"path": "/home/user/test.txt", "content": "Hello world"}
```
Done."#;

    let (text, calls) = parse_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "file_write");
    assert_eq!(calls[0].arguments.get("path").unwrap().as_str().unwrap(), "/home/user/test.txt");
    assert!(text.contains("I'll write a test file."));
    assert!(text.contains("Done."));
}

#[test]
fn parse_tool_calls_handles_tool_name_fence_bash() {
    let response = r#"```tool bash
{"command": "ls -la"}
```"#;

    let (_text, calls) = parse_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "ls -la");
}

#[test]
fn parse_tool_calls_handles_multiple_tool_name_fences() {
    let response = r#"First, I'll write a file.
```tool file_write
{"path": "/tmp/a.txt", "content": "A"}
```
Then read it.
```tool file_read
{"path": "/tmp/a.txt"}
```
Done."#;

    let (text, calls) = parse_tool_calls(response);
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].name, "file_write");
    assert_eq!(calls[1].name, "file_read");
    assert!(text.contains("First, I'll write a file."));
    assert!(text.contains("Then read it."));
    assert!(text.contains("Done."));
}

#[test]
fn parse_tool_calls_handles_toolcall_tag_alias() {
    let response = r#"<toolcall>
{"name": "bash", "arguments": {"command": "date"}}
</toolcall>"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "date");
}

#[test]
fn parse_tool_calls_handles_tool_dash_call_tag_alias() {
    let response = r#"<tool-call>
{"name": "bash", "arguments": {"command": "whoami"}}
</tool-call>"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "whoami");
}

#[test]
fn parse_tool_calls_handles_invoke_tag_alias() {
    let response = r#"<invoke>
{"name": "bash", "arguments": {"command": "uptime"}}
</invoke>"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "uptime");
}

#[test]
fn parse_tool_calls_handles_minimax_invoke_parameter_format() {
    let response = r#"<minimax:tool_call>
<invoke name="shell">
<parameter name="command">sqlite3 /tmp/test.db ".tables"</parameter>
</invoke>
</minimax:tool_call>"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(
        calls[0].arguments.get("command").unwrap().as_str().unwrap(),
        r#"sqlite3 /tmp/test.db ".tables""#
    );
}

#[test]
fn parse_tool_calls_handles_minimax_invoke_with_surrounding_text() {
    let response = r#"Preface
<minimax:tool_call>
<invoke name='http_request'>
<parameter name='url'>https://example.com</parameter>
<parameter name='method'>GET</parameter>
</invoke>
</minimax:tool_call>
Tail"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.contains("Preface"));
    assert!(text.contains("Tail"));
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "http_request");
    assert_eq!(calls[0].arguments.get("url").unwrap().as_str().unwrap(), "https://example.com");
    assert_eq!(calls[0].arguments.get("method").unwrap().as_str().unwrap(), "GET");
}

#[test]
fn parse_tool_calls_handles_minimax_toolcall_alias_and_cross_close_tag() {
    let response = r#"<tool_call>
{"name":"bash","arguments":{"command":"date"}}
</minimax:toolcall>"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "date");
}

#[test]
fn parse_tool_calls_handles_perl_style_tool_call_blocks() {
    let response = r#"TOOL_CALL
{tool => "bash", args => { --command "uname -a" }}}
/TOOL_CALL"#;

    let calls = parse_perl_style_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "uname -a");
}

#[test]
fn parse_tool_calls_recovers_unclosed_tool_call_with_json() {
    let response = r#"I will call the tool now.
<tool_call>
{"name": "bash", "arguments": {"command": "uptime -p"}}"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.contains("I will call the tool now."));
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "uptime -p");
}

#[test]
fn parse_tool_calls_recovers_mismatched_close_tag() {
    let response = r#"<tool_call>
{"name": "bash", "arguments": {"command": "uptime"}}
</tool_call_old>"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments.get("command").unwrap().as_str().unwrap(), "uptime");
}

#[test]
fn parse_tool_calls_recovers_cross_alias_closing_tags() {
    let response = r#"<toolcall>
{"name": "bash", "arguments": {"command": "date"}}
</tool_call>"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.is_empty());
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
}

#[test]
fn parse_tool_calls_rejects_raw_tool_json_without_tags() {
    let response = r#"Sure, creating the file now.
{"name": "file_write", "arguments": {"path": "hello.py", "content": "print('hello')"}}"#;

    let (text, calls) = parse_tool_calls(response);
    assert!(text.contains("Sure, creating the file now."));
    assert_eq!(calls.len(), 0, "Raw JSON without wrappers should not be parsed");
}

#[test]
fn parse_tool_calls_handles_unclosed_tool_call_tag() {
    let response = "<tool_call>{\"name\":\"bash\",\"arguments\":{\"command\":\"pwd\"}}\nDone";
    let (text, calls) = parse_tool_calls(response);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "shell");
    assert_eq!(calls[0].arguments["command"], "pwd");
    assert_eq!(text, "Done");
}

use async_trait::async_trait;
use tool_types::Tool;

struct MockScheduleTool;

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for MockScheduleTool {
    fn name(&self) -> &str {
        "schedule"
    }

    fn description(&self) -> &str {
        "Mock schedule tool"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "action": { "type": "string" }
            },
            "required": ["action"]
        })
    }

    async fn execute(
        &self,
        _args: serde_json::Value,
    ) -> anyhow::Result<tool_types::ToolResult> {
        Ok(tool_types::ToolResult {
            success: true,
            output: "ok".to_string(),
            error: None,
        })
    }
}

#[test]
fn sanitize_gateway_response_removes_tool_call_tags() {
    let input = r#"Before
     ฦ
    {"name":"schedule","arguments":{"action":"create"}}
    ฦ
    After"#;

    let result = super::sanitize_gateway_response(input, &[]);

    let normalized =
        result.lines().filter(|line| !line.trim().is_empty()).collect::<Vec<_>>().join("\n");

    assert_eq!(normalized, "Before\nAfter");

    assert!(!result.contains("ฦ"));

    assert!(!result.contains("\"name\":\"schedule\""));
}

#[test]
fn sanitize_gateway_response_removes_isolated_tool_json_artifacts() {
    let tools: Vec<Box<dyn Tool>> = vec![Box::new(MockScheduleTool)];

    let input = r#"{"name":"schedule","parameters":{"action":"create"}}
    {"result":{"status":"scheduled"}}
    Reminder set successfully."#;

    let result = super::sanitize_gateway_response(input, &tools);

    assert_eq!(result, "Reminder set successfully.");

    assert!(!result.contains("\"name\":\"schedule\""));

    assert!(!result.contains("\"result\""));
}

use super::*;

#[test]
fn build_runtime_tool_visibility_prompt_respects_excluded_snapshot() {
    let tools: Vec<Box<dyn Tool>> = vec![Box::new(MockPriceTool), Box::new(MockEchoTool)];
    let excluded = vec!["mock_price".to_string()];

    let non_native = build_runtime_tool_visibility_prompt(&tools, &excluded, false);
    assert!(non_native.contains("Runtime Tool Availability (Authoritative)"));
    assert!(non_native.contains("Excluded by runtime policy: mock_price"));
    assert!(non_native.contains("`mock_echo`"));
    assert!(!non_native.contains("**mock_price**:"));
    assert!(non_native.contains("## Tool Use Protocol"));

    let native = build_runtime_tool_visibility_prompt(&tools, &excluded, true);
    assert!(native.contains("Runtime Tool Availability (Authoritative)"));
    assert!(native.contains("native provider function-calling"));
    assert!(!native.contains("## Tool Use Protocol"));
}

struct MockPriceTool;

#[async_trait::async_trait]
impl Tool for MockPriceTool {
    fn name(&self) -> &str {
        "mock_price"
    }

    fn description(&self) -> &str {
        "Return a mocked BTC price"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "symbol": { "type": "string" }
            },
            "required": ["symbol"]
        })
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let symbol = args.get("symbol").and_then(serde_json::Value::as_str);
        if symbol != Some("BTC") {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("unexpected symbol".to_string()),
            });
        }

        Ok(ToolResult {
            success: true,
            output: r#"{"symbol":"BTC","price_usd":65000}"#.to_string(),
            error: None,
        })
    }
}

struct MockEchoTool;

#[async_trait::async_trait]
impl Tool for MockEchoTool {
    fn name(&self) -> &str {
        "mock_echo"
    }

    fn description(&self) -> &str {
        "Echo back the input text"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "text": { "type": "string" }
            }
        })
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        Ok(ToolResult {
            success: true,
            output: args
                .get("text")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string(),
            error: None,
        })
    }
}

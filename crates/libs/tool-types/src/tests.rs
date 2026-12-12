use super::*;
use async_trait::async_trait;
use serde_json::json;
use vw_api_tools::PermissionRequestDto;

struct DummyTool;

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for DummyTool {
    fn name(&self) -> &str {
        "dummy_tool"
    }

    fn description(&self) -> &str {
        "A deterministic test tool"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "value": { "type": "string" }
            }
        })
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        Ok(ToolResult {
            success: true,
            output: args
                .get("value")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string(),
            error: None,
        })
    }
}

#[test]
fn spec_uses_tool_metadata_and_schema() {
    let tool = DummyTool;
    let spec = tool.spec();

    assert_eq!(spec.name, "dummy_tool");
    assert_eq!(spec.description, "A deterministic test tool");
    assert_eq!(spec.parameters["type"], "object");
    assert_eq!(spec.parameters["properties"]["value"]["type"], "string");
}

#[tokio::test]
async fn execute_returns_expected_output() {
    let tool = DummyTool;
    let result = tool.execute(serde_json::json!({ "value": "hello-tool" })).await.unwrap();

    assert!(result.success);
    assert_eq!(result.output, "hello-tool");
    assert!(result.error.is_none());
}

#[test]
fn tool_result_serialization_roundtrip() {
    let result = ToolResult { success: false, output: String::new(), error: Some("boom".into()) };

    let json = serde_json::to_string(&result).unwrap();
    let parsed: ToolResult = serde_json::from_str(&json).unwrap();

    assert!(!parsed.success);
    assert_eq!(parsed.error.as_deref(), Some("boom"));
}

#[test]
fn tool_v2_dto_conversion_uses_structured_fields() {
    let tool = DummyTool;
    let spec = tool.spec();
    let dto = spec.to_dto();

    assert_eq!(dto.id.0, "dummy_tool");
    assert_eq!(dto.display_name, "dummy_tool");
    assert_eq!(dto.input_schema["properties"]["value"]["type"], "string");

    let result = ToolCallResult::from_legacy_result(ToolResult {
        success: true,
        output: "hello-dto".to_string(),
        error: None,
    });
    let dto = result.to_dto_with_meta(Some("dummy_tool"), Some("call-1"));

    assert_eq!(dto.tool_id.as_ref().map(|id| id.0.as_str()), Some("dummy_tool"));
    assert_eq!(dto.tool_use_id.as_deref(), Some("call-1"));
    assert_eq!(dto.success, Some(true));
    assert_eq!(dto.model_result, json!("hello-dto"));
}

#[test]
fn tool_result_dto_preserves_permission_request() {
    let mut result = ToolCallResult::from_legacy_result(ToolResult {
        success: false,
        output: String::new(),
        error: Some("Approval required".to_string()),
    });
    result.permission_request = Some(PermissionRequestDto {
        reason: "Approval required for file write".to_string(),
        warning: Some("High-risk path".to_string()),
        updated_input: Some(json!({"path": "src/main.rs"})),
    });

    let dto = result.to_dto_with_meta(Some("file_write"), Some("call-2"));

    let permission_request = dto.permission_request.expect("permission request should exist");
    assert_eq!(permission_request.reason, "Approval required for file write");
    assert_eq!(permission_request.warning.as_deref(), Some("High-risk path"));
    assert_eq!(permission_request.updated_input, Some(json!({"path": "src/main.rs"})));
}

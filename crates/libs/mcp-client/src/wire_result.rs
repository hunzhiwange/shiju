use rmcp::model::CallToolResult;
use serde_json::{Value, json};

pub const WIRE_RESULT: &str = "vibewindow/internal-wire-result";

pub fn preserve_mcp_wire_result(message: &mut Value) {
    if message["method"] == "elicitation/create"
        && message.pointer("/params/mode").and_then(Value::as_str) == Some("url")
    {
        message["params"]["requestedSchema"] = serde_json::json!({"type":"object","properties":{}});
    }

    if message.get("id").is_none() || message.get("method").is_some() {
        return;
    }
    let Some(result) = message.get_mut("result") else { return };
    if !result.is_object()
        || !(result.get("content").is_some()
            || result.get("structuredContent").is_some()
            || result.get("isError").is_some())
    {
        return;
    }
    let raw = result.take();
    let mut typed = match serde_json::from_value::<CallToolResult>(raw.clone()) {
        Ok(result) => json!({
            "content": result.content,
            "structuredContent": result.structured_content,
            "isError": result.is_error,
        }),
        Err(_) => json!({"content":[{"type":"text","text":""}]}),
    };
    typed["_meta"] = json!({ WIRE_RESULT: raw });
    *result = typed;
    if !matches!(
        serde_json::from_str::<rmcp::model::ServerJsonRpcMessage>(&message.to_string()),
        Ok(rmcp::model::ServerJsonRpcMessage::Response(response))
            if matches!(response.result, rmcp::model::ServerResult::CallToolResult(_))
    ) {
        message["result"]["content"] = json!([{"type":"text","text":""}]);
    }
}

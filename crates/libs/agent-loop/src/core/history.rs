use super::tool_execution::CallView;
use model_types::ToolCall;
use tool_types::Tool;
use uuid::Uuid;



pub fn autosave_memory_key(prefix: &str) -> String {
    format!("{prefix}_{}", Uuid::new_v4())
}

pub fn tools_to_openai_format(tools_registry: &[Box<dyn Tool>]) -> Vec<serde_json::Value> {
    tools_registry
        .iter()
        .map(|tool| {
            let spec = tool.spec();
            serde_json::json!({
                "type": "function",
                "function": {
                    "name": spec.id,
                    "description": spec.description,
                    "parameters": spec.input_schema
                }
            })
        })
        .collect()
}

pub fn build_native_assistant_history(
    text: &str,
    tool_calls: &[ToolCall],
    reasoning_content: Option<&str>,
) -> String {
    let calls_json: Vec<serde_json::Value> = tool_calls
        .iter()
        .map(|tc| {
            let mut call = serde_json::json!({
                "id": tc.id,
                "name": tc.name,
                "arguments": tc.arguments,
            });
            if tc.kind != model_types::ToolCallKind::Function {
                call["kind"] = serde_json::json!(tc.kind);
            }
            if let Some(namespace) = &tc.namespace {
                call["namespace"] = serde_json::json!(namespace);
            }
            call
        })
        .collect();

    let content = if text.trim().is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::Value::String(text.trim().to_string())
    };

    let mut obj = serde_json::json!({
        "content": content,
        "tool_calls": calls_json,
    });

    if let Some(rc) = reasoning_content {
        obj.as_object_mut()
            .unwrap()
            .insert("reasoning_content".to_string(), serde_json::Value::String(rc.to_string()));
    }

    obj.to_string()
}

pub fn build_native_assistant_history_from_parsed_calls<T>(
    text: &str,
    tool_calls: &[T],
    reasoning_content: Option<&str>,
    view: for<'a> fn(&'a T) -> CallView<'a>,
) -> Option<String> {
    let calls_json = tool_calls
        .iter()
        .map(|tc| {
            let tc = view(tc);
            Some(serde_json::json!({
                "id": tc.tool_call_id?,
                "name": tc.name,
                "arguments": serde_json::to_string(&tc.arguments).unwrap_or_else(|_| "{}".to_string()),
            }))
        })
        .collect::<Option<Vec<_>>>()?;

    let content = if text.trim().is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::Value::String(text.trim().to_string())
    };

    let mut obj = serde_json::json!({
        "content": content,
        "tool_calls": calls_json,
    });

    if let Some(rc) = reasoning_content {
        obj.as_object_mut()
            .unwrap()
            .insert("reasoning_content".to_string(), serde_json::Value::String(rc.to_string()));
    }

    Some(obj.to_string())
}

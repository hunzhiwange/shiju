use std::collections::HashMap;

use acp_types::AcpJsonRpcMessage;
use serde_json::{Map, Value, json};
use vw_api_tools::{StructuredPatchHunkDto, ToolResultContentDto, ToolResultDto};

use session_ui_types as ui_types;

use crate::StreamEvent;
use model_types::ToolCall;

#[derive(Default)]
pub struct AcpToolUpdates {
    calls: HashMap<String, AcpToolDetails>,
}

#[derive(Default)]
struct AcpToolDetails {
    kind: Option<String>,
    title: Option<String>,
    input: Option<String>,
}

fn extract_text_content(value: &Value) -> Option<&str> {
    let object = value.as_object()?;
    let content_type = object.get("type").and_then(Value::as_str)?;
    match content_type {
        "text" => object.get("text").and_then(Value::as_str),
        "resource_link" => object.get("uri").and_then(Value::as_str),
        "resource" => object
            .get("resource")
            .and_then(Value::as_object)
            .and_then(|resource| resource.get("uri"))
            .and_then(Value::as_str),
        _ => None,
    }
}

fn json_number_to_i64(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_u64().map(|raw| raw as i64))
        .or_else(|| value.as_f64().map(|raw| raw as i64))
}

fn token_usage_value(source: &serde_json::Map<String, Value>, keys: &[&str]) -> i64 {
    keys.iter().find_map(|key| source.get(*key).and_then(json_number_to_i64)).unwrap_or_default()
}

fn session_update_payload_from_message(
    message: &AcpJsonRpcMessage,
) -> Option<serde_json::Map<String, Value>> {
    let mut root = serde_json::to_value(message).ok()?;
    let Value::Object(mut params) = root.as_object_mut()?.remove("params")? else {
        return None;
    };
    match params.remove("update")? {
        Value::Object(update) => Some(update),
        _ => None,
    }
}

fn tool_kind_from_update(update: &Map<String, Value>) -> Option<&str> {
    update.get("kind").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty())
}

fn tool_title_from_update(update: &Map<String, Value>) -> Option<&str> {
    update.get("title").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty())
}

fn transcript_tool_name(update: &Map<String, Value>) -> String {
    tool_kind_from_update(update)
        .or_else(|| tool_title_from_update(update))
        .unwrap_or("tool_call")
        .to_string()
}

fn transcript_tool_title(update: &Map<String, Value>, tool_name: &str) -> String {
    tool_title_from_update(update).unwrap_or(tool_name).to_string()
}

fn tool_input_string(update: &Map<String, Value>) -> String {
    match update.get("rawInput").or_else(|| update.get("input")) {
        Some(Value::String(value)) => value.clone(),
        Some(Value::Null) | None => "{}".to_string(),
        Some(value) => serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string()),
    }
}

fn extract_tool_result_text_value(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(boolean) => Some(boolean.to_string()),
        Value::Array(values) => values.iter().find_map(extract_tool_result_text_value),
        Value::Object(object) => {
            for key in [
                "model_result",
                "output",
                "content",
                "text",
                "stdout",
                "stderr",
                "message",
                "data",
                "value",
            ] {
                if let Some(extracted) = object.get(key).and_then(extract_tool_result_text_value)
                    && !extracted.trim().is_empty()
                {
                    return Some(extracted);
                }
            }
            None
        }
    }
}

fn structured_patch_diff_text(hunks: &[StructuredPatchHunkDto]) -> Option<String> {
    if hunks.is_empty() {
        return None;
    }

    let mut diff = String::new();
    let mut current_path = String::new();
    for hunk in hunks {
        let Some(path) = hunk.path.as_deref().map(str::trim).filter(|path| !path.is_empty()) else {
            continue;
        };
        if path != current_path {
            if !diff.is_empty() && !diff.ends_with('\n') {
                diff.push('\n');
            }
            diff.push_str("--- a/");
            diff.push_str(path);
            diff.push('\n');
            diff.push_str("+++ b/");
            diff.push_str(path);
            diff.push('\n');
            current_path = path.to_string();
        }
        if !hunk.header.trim().is_empty() {
            diff.push_str(&hunk.header);
            diff.push('\n');
        }
        for line in &hunk.lines {
            diff.push_str(line);
            diff.push('\n');
        }
    }

    (!diff.trim().is_empty()).then_some(diff)
}

fn extract_tool_result_dto_text(result: &ToolResultDto) -> Option<String> {
    for block in &result.content {
        match block {
            ToolResultContentDto::Text { text } if !text.trim().is_empty() => {
                return Some(text.clone());
            }
            ToolResultContentDto::Json { value } => {
                if let Some(text) = extract_tool_result_text_value(value)
                    && !text.trim().is_empty()
                {
                    return Some(text);
                }
            }
            ToolResultContentDto::StructuredPatch { hunks } if !hunks.is_empty() => {
                if let Some(text) = structured_patch_diff_text(hunks) {
                    return Some(text);
                }
            }
            _ => {}
        }
    }

    extract_tool_result_text_value(&result.model_result)
        .or_else(|| extract_tool_result_text_value(&result.data))
}

fn parse_tool_result_dto(update: &Map<String, Value>) -> Option<ToolResultDto> {
    update
        .get("rawOutput")
        .or_else(|| update.get("result"))
        .cloned()
        .and_then(|value| serde_json::from_value::<ToolResultDto>(value).ok())
}

fn normalize_tool_status(update: &Map<String, Value>, result: Option<&ToolResultDto>) -> String {
    if let Some(status) = update.get("status").and_then(Value::as_str) {
        let normalized = status.trim().to_ascii_lowercase();
        if normalized == "in_progress"
            || normalized.contains("running")
            || normalized.contains("pending")
        {
            return "running".to_string();
        }
        if normalized.contains("error")
            || normalized.contains("fail")
            || normalized.contains("deny")
        {
            return "error".to_string();
        }
        if normalized.contains("complete")
            || normalized.contains("done")
            || normalized.contains("success")
        {
            return "completed".to_string();
        }
        if !normalized.is_empty() {
            return normalized;
        }
    }

    match result.and_then(|dto| dto.success) {
        Some(true) => "completed".to_string(),
        Some(false) => "error".to_string(),
        None if update.contains_key("rawOutput") => "completed".to_string(),
        None => "running".to_string(),
    }
}

fn metadata_from_tool_result(result: Option<&ToolResultDto>) -> Value {
    result
        .and_then(|dto| dto.render_hint.as_ref())
        .map(|hint| hint.metadata.clone())
        .filter(|value| !value.is_null())
        .unwrap_or_else(|| json!({}))
}

fn output_from_tool_update(update: &Map<String, Value>, result: Option<&ToolResultDto>) -> String {
    if let Some(result) = result
        && let Some(text) = extract_tool_result_dto_text(result)
    {
        return text;
    }

    update
        .get("rawOutput")
        .or_else(|| update.get("output"))
        .and_then(extract_tool_result_text_value)
        .filter(|text| !text.trim().is_empty())
        .or_else(|| update.get("content").and_then(extract_tool_result_text_value))
        .or_else(|| {
            update.get("rawOutput").or_else(|| update.get("output")).and_then(|value| {
                serde_json::to_string(value).ok().filter(|text| !text.trim().is_empty())
            })
        })
        .unwrap_or_default()
}

fn error_from_tool_update(status: &str, output: &str) -> Option<String> {
    if status == "error" {
        let trimmed = output.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    None
}

fn remote_tool_update_from_update(
    tools: &mut AcpToolUpdates,
    update: &Map<String, Value>,
) -> Option<StreamEvent> {
    let update_type = update.get("sessionUpdate").and_then(Value::as_str)?;
    if update_type != "tool_call" && update_type != "tool_call_update" {
        return None;
    }

    let tool_call_id = update.get("toolCallId").and_then(Value::as_str)?.trim();
    if tool_call_id.is_empty() {
        return None;
    }

    let details = tools.calls.entry(tool_call_id.to_string()).or_default();
    if let Some(kind) = tool_kind_from_update(update) {
        details.kind = Some(kind.to_string());
    }
    if let Some(title) = tool_title_from_update(update) {
        details.title = Some(title.to_string());
    }
    if update.contains_key("rawInput") || update.contains_key("input") {
        details.input = Some(tool_input_string(update));
    }
    let tool_name = details.kind.as_deref().or(details.title.as_deref()).unwrap_or("tool_call");
    let tool_title = details.title.as_deref().unwrap_or(tool_name);
    let result = parse_tool_result_dto(update);
    let status = normalize_tool_status(update, result.as_ref());
    let input = details.input.as_deref().unwrap_or("{}");
    let output = output_from_tool_update(update, result.as_ref());
    let error = error_from_tool_update(&status, &output);
    let summary = result
        .as_ref()
        .and_then(|dto| dto.render_hint.as_ref())
        .and_then(|hint| hint.summary.clone());
    let render_hint = result.as_ref().and_then(|dto| dto.render_hint.clone());

    Some(StreamEvent::RemoteToolUpdate {
        call_id: tool_call_id.to_string(),
        name: tool_name.to_string(),
        is_initial: update_type == "tool_call",
        payload: json!({
            "status": status,
            "toolCallId": tool_call_id,
            "input": input,
            "title": tool_title,
            "metadata": metadata_from_tool_result(result.as_ref()),
            "output": output,
            "error": error,
            "summary": summary,
            "renderHint": render_hint,
            "result": result,
        }),
    })
}

fn extract_delta_from_update(update: &Map<String, Value>) -> Option<String> {
    if update.get("sessionUpdate").and_then(Value::as_str) != Some("agent_message_chunk") {
        return None;
    }
    let content = update.get("content")?;
    let text = extract_text_content(content).or_else(|| content.as_str())?;
    if text.trim_start().starts_with("Warning: Falling back from WebSockets to HTTPS transport.") {
        tracing::debug!("ACP transport fell back from WebSockets to HTTPS");
        return None;
    }
    (!text.is_empty()).then(|| text.to_string())
}

pub fn extract_delta_from_acp_message(message: &AcpJsonRpcMessage) -> Option<String> {
    let update = session_update_payload_from_message(message)?;
    extract_delta_from_update(&update)
}

fn extract_reasoning_delta_from_update(update: &Map<String, Value>) -> Option<String> {
    if update.get("sessionUpdate").and_then(Value::as_str) != Some("agent_thought_chunk") {
        return None;
    }
    let content = update.get("content")?;
    let text = extract_text_content(content).or_else(|| content.as_str())?;
    (!text.is_empty()).then(|| text.to_string())
}

pub fn extract_reasoning_delta_from_acp_message(message: &AcpJsonRpcMessage) -> Option<String> {
    let update = session_update_payload_from_message(message)?;
    extract_reasoning_delta_from_update(&update)
}

fn extract_tool_call_from_update(update: &Map<String, Value>) -> Option<ToolCall> {
    let update_type = update.get("sessionUpdate").and_then(Value::as_str)?;
    if update_type != "tool_call" && update_type != "tool_call_update" {
        return None;
    }

    let id = update.get("toolCallId").and_then(Value::as_str)?.trim();
    if id.is_empty() {
        return None;
    }

    let name = transcript_tool_title(update, &transcript_tool_name(update));

    let arguments = update
        .get("rawInput")
        .and_then(|value| serde_json::to_string(value).ok())
        .unwrap_or_else(|| "{}".to_string());

    Some(ToolCall {
        kind: Default::default(),
        namespace: None,
        id: id.to_string(),
        name,
        arguments,
    })
}

pub fn extract_tool_call_from_acp_message(message: &AcpJsonRpcMessage) -> Option<ToolCall> {
    let update = session_update_payload_from_message(message)?;
    extract_tool_call_from_update(&update)
}

fn extract_usage_from_update(update: &Map<String, Value>) -> Option<ui_types::TokenUsage> {
    if update.get("sessionUpdate").and_then(Value::as_str) != Some("usage_update") {
        return None;
    }
    let source = update
        .get("_meta")
        .and_then(Value::as_object)
        .and_then(|meta| meta.get("usage"))
        .and_then(Value::as_object)
        .unwrap_or(update);
    Some(ui_types::TokenUsage {
        input_tokens: token_usage_value(source, &["input_tokens", "inputTokens"]),
        output_tokens: token_usage_value(source, &["output_tokens", "outputTokens"]),
        cached_tokens: token_usage_value(
            source,
            &["cache_read_input_tokens", "cacheReadInputTokens", "cached_tokens", "cachedTokens"],
        ),
        reasoning_tokens: token_usage_value(source, &["thought_tokens", "reasoning_tokens"]),
    })
}

#[cfg(test)]
fn extract_usage_from_acp_message(message: &AcpJsonRpcMessage) -> Option<ui_types::TokenUsage> {
    let update = session_update_payload_from_message(message)?;
    extract_usage_from_update(&update)
}

fn forward_acp_update(
    update: &Map<String, Value>,
    on_event: &mut impl FnMut(StreamEvent),
    latest_usage: &mut ui_types::TokenUsage,
    delta_count: &mut usize,
    tools: &mut AcpToolUpdates,
    tool_input_preview: fn(&str) -> String,
) {
    let Some(update_type) = update.get("sessionUpdate").and_then(Value::as_str) else {
        return;
    };
    match update_type {
        "agent_message_chunk" => {
            if let Some(delta) = extract_delta_from_update(update)
                && !delta.is_empty()
            {
                *delta_count = delta_count.saturating_add(1);
                on_event(StreamEvent::Delta(delta));
            }
        }
        "agent_thought_chunk" => {
            if let Some(reasoning) = extract_reasoning_delta_from_update(update)
                && !reasoning.is_empty()
            {
                on_event(StreamEvent::ReasoningDelta(reasoning));
            }
        }
        "tool_call" | "tool_call_update" => {
            if let Some(tool_update) = remote_tool_update_from_update(tools, update) {
                *delta_count = delta_count.saturating_add(1);
                on_event(tool_update);
            }
            if tracing::enabled!(target: "vw_agent", tracing::Level::INFO)
                && let Some(tool_call) = extract_tool_call_from_update(update)
            {
                tracing::info!(
                    target: "vw_agent",
                    tool_call_id = %tool_call.id,
                    tool_name = %tool_call.name,
                    tool_input = %tool_input_preview(&tool_call.arguments),
                    "received ACP remote tool update; not forwarding as local tool call"
                );
            }
        }
        "usage_update" => {
            if let Some(usage) = extract_usage_from_update(update) {
                *latest_usage = usage;
            }
        }
        _ => {}
    }
}

pub fn forward_acp_message(
    message: &AcpJsonRpcMessage,
    on_event: &mut impl FnMut(StreamEvent),
    latest_usage: &mut ui_types::TokenUsage,
    delta_count: &mut usize,
    tools: &mut AcpToolUpdates,
    tool_input_preview: fn(&str) -> String,
) {
    let Some(update) = session_update_payload_from_message(message) else {
        return;
    };
    forward_acp_update(&update, on_event, latest_usage, delta_count, tools, tool_input_preview);
}

#[allow(dead_code)]
#[expect(clippy::too_many_arguments, reason = "Single-pass ACP message dispatcher")]
pub(super) fn dispatch_acp_message(
    message: &AcpJsonRpcMessage,
    employee: bool,
    capture_request_usage: bool,
    request_usage: &mut HashMap<String, vw_api_usage::UsageTokens>,
    on_event: &mut impl FnMut(StreamEvent),
    latest_usage: &mut ui_types::TokenUsage,
    delta_count: &mut usize,
    tools: &mut AcpToolUpdates,
    tool_input_preview: fn(&str) -> String,
) {
    let Some(update) = session_update_payload_from_message(message) else {
        return;
    };
    if capture_request_usage && let Some((id, usage)) = request_usage_from_update(&update) {
        if request_usage.len() < 4096 || request_usage.contains_key(&id) {
            request_usage.insert(id, usage);
        } else {
            tracing::warn!("ACP request usage observation limit reached");
        }
    }
    if employee {
        if let Some(delta) = extract_delta_from_update(&update)
            && !delta.is_empty()
        {
            *delta_count = delta_count.saturating_add(1);
            on_event(StreamEvent::Delta(delta));
        }
        return;
    }
    forward_acp_update(&update, on_event, latest_usage, delta_count, tools, tool_input_preview);
}
#[cfg(test)]
#[path = "updates_tests.rs"]
mod updates_tests;

fn request_usage_from_update(
    update: &Map<String, Value>,
) -> Option<(String, vw_api_usage::UsageTokens)> {
    use vw_api_usage::*;
    if update.get("sessionUpdate")?.as_str()? != "usage_update" {
        return None;
    }
    let usage = update.get("_meta")?.get("usage")?;
    let id = usage.get("request_id").or_else(|| usage.get("requestId"))?.as_str()?;
    if id.trim().is_empty() || id.len() > 512 || id.contains('\0') {
        return None;
    }
    let read = |keys: &[&str]| keys.iter().find_map(|key| usage.get(*key).and_then(Value::as_u64));
    let tokens = UsageTokens {
        input: read(&["input_tokens", "inputTokens"]),
        output: read(&["output_tokens", "outputTokens"]),
        reasoning: read(&["reasoning_tokens", "thought_tokens"]),
        cache_read: read(&["cache_read_input_tokens", "cached_tokens"]),
        cache_creation: read(&["cache_creation_input_tokens"]),
        cache_creation_1h: None,
        input_semantics: UsageInputSemantics::Unknown,
        reasoning_semantics: UsageReasoningSemantics::Unknown,
    };
    if tokens.input.is_none() && tokens.output.is_none() {
        return None;
    }
    Some((id.to_owned(), tokens))
}

pub fn request_usage(message: &AcpJsonRpcMessage) -> Option<(String, vw_api_usage::UsageTokens)> {
    let update = session_update_payload_from_message(message)?;
    request_usage_from_update(&update)
}

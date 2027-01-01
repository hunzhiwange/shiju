use crate::processor_events::StreamEvent;
use crate::runner_host::RunnerHost;
use session_port::ui_types as models;
use std::collections::HashSet;
use tool_assembly::runtime::ToolRuntimeContext;
use tool_types::todo_ids::is_todo_write_tool_id;

pub const TODO_UPDATE_SYSTEM_REMINDER: &str = "<system-reminder>当前计划中仍有 in_progress 待办。如有进度变化，请在下一轮按需一并调用 TodoWrite（merge:true，只传已知 id 和变化的 status）同步状态；无变化则直接继续执行。</system-reminder>";

pub fn inject_todo_update_reminder(llm_messages: &mut Vec<serde_json::Value>) -> bool {
    if let Some(last_tool) = llm_messages.last_mut().filter(|message| {
        message.get("role").and_then(serde_json::Value::as_str) == Some("tool")
            && message.get("content").and_then(serde_json::Value::as_str).is_some()
    }) && let Some(content) = last_tool
        .get_mut("content")
        .and_then(|value| match value {
            serde_json::Value::String(text) => Some(text),
            _ => None,
        })
    {
        if content.contains(TODO_UPDATE_SYSTEM_REMINDER) {
            return false;
        }
        if !content.is_empty() {
            content.push_str("\n\n");
        }
        content.push_str(TODO_UPDATE_SYSTEM_REMINDER);
        return true;
    }

    if llm_messages
        .last()
        .and_then(|message| message.get("content"))
        .and_then(serde_json::Value::as_str)
        .is_some_and(|content| content.contains(TODO_UPDATE_SYSTEM_REMINDER))
    {
        return false;
    }
    llm_messages.push(serde_json::json!({
        "role": "user",
        "content": TODO_UPDATE_SYSTEM_REMINDER,
    }));
    true
}

#[allow(clippy::too_many_arguments)]
pub fn maybe_update_todos_after_work<H: RunnerHost>(
    _session: &mut crate::session_memory::Session,
    ctx: &ToolRuntimeContext<H::CtxHost>,
    _model: Option<String>,
    _base_system: &str,
    allowed_tools: &HashSet<String>,
    llm_messages: &mut Vec<serde_json::Value>,
    _total_usage: &mut models::TokenUsage,
    _on_event: &mut impl FnMut(StreamEvent) -> bool,
    tool_state: &mut crate::runner_types::ToolSessionState,
) -> bool {
    if !allowed_tools.iter().any(|name| is_todo_write_tool_id(name)) {
        return false;
    }
    if !crate::runner_todos::has_active_todo(ctx, tool_state) {
        return false;
    }
    // Inject a lightweight reminder into the next regular turn without mutating
    // the system prompt or tool schema, preserving KV/Prompt Cache and avoiding
    // an extra full-context LLM round-trip.
    inject_todo_update_reminder(llm_messages);
    false
}

fn is_status_update(call: &model_types::ToolCall) -> bool {
    if call.kind != model_types::ToolCallKind::Function
        || call.namespace.is_some()
        || !is_todo_write_tool_id(&call.name)
    {
        return false;
    }
    let Ok(args) = serde_json::from_str::<serde_json::Value>(&call.arguments) else {
        return false;
    };
    args["merge"] == true
        && args["todos"].as_array().is_some_and(|items| {
            !items.is_empty()
                && items.iter().all(|item| {
                    !item["id"].is_null()
                        && item["status"].is_string()
                        && item["content"].is_null()
                        && item["priority"].is_null()
                })
        })
}

pub fn apply_todo_update_step(
    llm_messages: &mut Vec<serde_json::Value>,
    total_usage: &mut models::TokenUsage,
    mut step_out: crate::llm_step::LlmStep,
    mut run_todowrite: impl FnMut(&model_types::ToolCall) -> String,
) -> bool {
    total_usage.input_tokens += step_out.usage.input_tokens;
    total_usage.output_tokens += step_out.usage.output_tokens;
    total_usage.cached_tokens += step_out.usage.cached_tokens;
    total_usage.reasoning_tokens += step_out.usage.reasoning_tokens;

    // Only advertise calls that will have matching tool results in the next request.
    step_out.tool_calls.retain(is_status_update);
    if step_out.tool_calls.is_empty() {
        return false;
    }

    llm_messages.push(crate::runner_messages::tool_calls_to_assistant_message(
        &step_out.tool_calls,
        &step_out.reasoning_content,
    ));

    for call in step_out.tool_calls {
        let content = run_todowrite(&call);
        llm_messages.push(crate::runner_messages::tool_result_to_message(&call.id, &content));
    }

    true
}

#[cfg(test)]
#[path = "runner_todo_updates_tests.rs"]
mod tests;

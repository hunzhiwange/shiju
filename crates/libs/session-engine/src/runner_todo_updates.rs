use crate::processor_events::StreamEvent;
use crate::runner_host::RunnerHost;
use session_port::ui_types as models;
use std::collections::HashSet;
use tool_assembly::runtime::ToolRuntimeContext;
use tool_types::todo_ids::{TODO_WRITE_TOOL_ALIAS, TODO_WRITE_TOOL_ID, is_todo_write_tool_id};

pub fn maybe_update_todos_after_work<H: RunnerHost>(
    session: &mut crate::session_memory::Session,
    ctx: &ToolRuntimeContext<H::CtxHost>,
    model: Option<String>,
    base_system: &str,
    allowed_tools: &HashSet<String>,
    llm_messages: &mut Vec<serde_json::Value>,
    total_usage: &mut models::TokenUsage,
    on_event: &mut impl FnMut(StreamEvent) -> bool,
    tool_state: &mut crate::runner_types::ToolSessionState,
    reliability: &agent_config::runtime::ReliabilityConfig,
) -> bool {
    if !allowed_tools.iter().any(|name| is_todo_write_tool_id(name)) {
        return false;
    }
    if !crate::runner_todos::has_incomplete_todos(&ctx.session) {
        return false;
    }
    let mut only_todowrite = HashSet::<String>::new();
    only_todowrite.insert(TODO_WRITE_TOOL_ID.to_string());
    only_todowrite.insert(TODO_WRITE_TOOL_ALIAS.to_string());

    let mut noop = |_ev: StreamEvent| true;
    let available_tool_specs = H::tool_specs(ctx);

    let system = [
        base_system.to_string(),
        "根据已有的实际执行和验证结果，用 TodoWrite 增量更新状态。使用 merge:true，只传已知任务的 id 和变化的 status。补记所有已验证完成但仍标为未完成的待办，包括之前遗漏的项。可在同一调用中将下一项设为 in_progress，最多一项进行中。失败、阻塞或待验证的任务保留未完成状态。没有状态变化或无法确认任务 id 时跳过工具调用。此步骤仅更新待办。".to_string(),
    ];

    let step_out = match crate::llm_runner::run_llm_step_with_retry::<H::Stream>(
        &ctx.session,
        llm_messages,
        &system,
        model,
        &serde_json::Value::Object(serde_json::Map::new()),
        &available_tool_specs,
        &only_todowrite,
        &mut noop,
        reliability.provider_retries,
        reliability.provider_backoff_ms,
        ctx.tool_use_context().abort_token(),
    ) {
        Ok(v) => v,
        Err(_) => return false,
    };

    apply_todo_update_step(llm_messages, total_usage, step_out, |call| {
        crate::tools_exec::run_tool_and_record::<H::CtxHost>(
            session,
            &call.name,
            &call.arguments,
            ctx,
            true,
            on_event,
            tool_state,
        )
        .unwrap_or_default()
    })
}

pub fn apply_todo_update_step(
    llm_messages: &mut Vec<serde_json::Value>,
    total_usage: &mut models::TokenUsage,
    step_out: crate::llm_step::LlmStep,
    mut run_todowrite: impl FnMut(&model_types::ToolCall) -> String,
) -> bool {
    total_usage.input_tokens += step_out.usage.input_tokens;
    total_usage.output_tokens += step_out.usage.output_tokens;
    total_usage.cached_tokens += step_out.usage.cached_tokens;
    total_usage.reasoning_tokens += step_out.usage.reasoning_tokens;

    if step_out.tool_calls.is_empty() {
        return false;
    }

    llm_messages.push(crate::runner_messages::tool_calls_to_assistant_message(
        &step_out.tool_calls,
        &step_out.reasoning_content,
    ));

    let mut ran = false;

    for call in step_out.tool_calls {
        if !is_todo_write_tool_id(&call.name) {
            continue;
        }
        ran = true;

        let content = run_todowrite(&call);

        llm_messages.push(crate::runner_messages::tool_result_to_message(&call.id, &content));
    }

    ran
}

#[cfg(test)]
#[path = "runner_todo_updates_tests.rs"]
mod tests;

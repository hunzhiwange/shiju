use crate::app::agent::multimodal::ocr::{ImageTextExtractor, SessionImageTextExtractor};
use crate::app::agent::observability::Observer;
use crate::app::agent::tools::ToolSpec;
use anyhow::Result;
use model_types::{ChatMessage, Provider};
use tokio_util::sync::CancellationToken;

use super::super::super::parsing::{
    ParsedToolCall, detect_tool_call_parse_issue, parse_structured_tool_calls, parse_tool_calls,
};
use super::super::super::utils::scrub_credentials;
use super::super::history::{
    build_native_assistant_history, build_native_assistant_history_from_parsed_calls,
};

#[cfg(test)]
#[path = "llm_round_tests.rs"]
mod llm_round_tests;

pub(super) type LlmRoundResult = agent_loop::core::llm_round::LlmRoundResult<ParsedToolCall>;

#[allow(clippy::too_many_arguments)]
pub(super) async fn run_llm_round(
    provider: &dyn Provider,
    history: &[ChatMessage],
    observer: &dyn Observer,
    provider_name: &str,
    model: &str,
    temperature: f64,
    channel_name: &str,
    multimodal_config: &crate::app::agent::config::MultimodalConfig,
    cancellation_token: Option<&CancellationToken>,
    hooks: Option<&crate::app::agent::hooks::HookRunner>,
    tool_specs: &[ToolSpec],
    use_native_tools: bool,
    turn_id: &str,
    iteration: usize,
) -> Result<LlmRoundResult> {
    let extractor = SessionImageTextExtractor::new();
    run_llm_round_with_extractor(
        provider,
        history,
        observer,
        provider_name,
        model,
        temperature,
        channel_name,
        multimodal_config,
        cancellation_token,
        hooks,
        tool_specs,
        use_native_tools,
        turn_id,
        iteration,
        &extractor,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn run_llm_round_with_extractor(
    provider: &dyn Provider,
    history: &[ChatMessage],
    observer: &dyn Observer,
    provider_name: &str,
    model: &str,
    temperature: f64,
    channel_name: &str,
    multimodal_config: &crate::app::agent::config::MultimodalConfig,
    cancellation_token: Option<&CancellationToken>,
    hooks: Option<&crate::app::agent::hooks::HookRunner>,
    tool_specs: &[ToolSpec],
    use_native_tools: bool,
    turn_id: &str,
    iteration: usize,
    extractor: &dyn ImageTextExtractor,
) -> Result<LlmRoundResult> {
    agent_loop::core::llm_round::run_llm_round_with_extractor(
        &services(),
        provider,
        history,
        observer,
        provider_name,
        model,
        temperature,
        channel_name,
        multimodal_config,
        cancellation_token,
        hooks,
        tool_specs,
        use_native_tools,
        turn_id,
        iteration,
        extractor,
    )
    .await
}

fn services() -> agent_loop::core::llm_round::LlmServices<ParsedToolCall> {
    agent_loop::core::llm_round::LlmServices {
        parse_structured: parse_structured_tool_calls,
        parse_text: parse_tool_calls,
        detect_issue: detect_tool_call_parse_issue,
        call_id_mut: |call| &mut call.tool_call_id,
        history_parsed: build_native_assistant_history_from_parsed_calls,
        history_native: build_native_assistant_history,
        scrub_credentials,
        token_usage: crate::plugins::hook_model::token_usage,
        emit_model: |status, usage| {
            Box::pin(crate::plugins::hook_model::emit::<crate::tools::context::AgentContextHost>(
                status, usage,
            ))
        },
    }
}

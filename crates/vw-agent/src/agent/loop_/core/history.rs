use super::super::parsing::ParsedToolCall;
#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub use agent_loop::core::history::build_native_assistant_history;
#[cfg(any(test, target_arch = "wasm32"))]
pub use agent_loop::core::history::{build_native_assistant_history, tools_to_openai_format};
pub(crate) fn build_native_assistant_history_from_parsed_calls(
    text: &str,
    calls: &[ParsedToolCall],
    reasoning: Option<&str>,
) -> Option<String> {
    agent_loop::core::history::build_native_assistant_history_from_parsed_calls(
        text,
        calls,
        reasoning,
        |call| agent_loop::core::tool_execution::CallView {
            name: &call.name,
            arguments: &call.arguments,
            tool_call_id: call.tool_call_id.as_deref(),
        },
    )
}

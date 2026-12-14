pub use channel_support::format::*;

pub fn split_internal_progress_delta(delta: &str) -> (bool, &str) {
    channel_support::format::split_internal_progress_delta(
        delta,
        agent_loop::progress::DRAFT_PROGRESS_SENTINEL,
        agent_loop::progress::DRAFT_WS_EVENT_SENTINEL,
    )
}

pub fn sanitize_channel_response(response: &str, tools: &[Box<dyn tool_types::Tool>]) -> String {
    let visible = session_engine::child_agent::history::visible_answer_from_execution_output(response);
    channel_support::format::sanitize_visible_channel_response(&visible, tools)
}

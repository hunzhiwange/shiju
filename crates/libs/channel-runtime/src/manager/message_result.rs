use super::*;

pub enum LlmExecutionResult {
    Completed(Result<Result<ChannelProcessorResponse, anyhow::Error>, tokio::time::error::Elapsed>),

    Cancelled,
}

pub fn reaction_done_emoji(result: &LlmExecutionResult) -> &'static str {
    match result {
        LlmExecutionResult::Completed(Ok(Ok(_))) => "\u{2705}",
        _ => "\u{26A0}\u{FE0F}",
    }
}

#[cfg(test)]
#[path = "message_result_tests.rs"]
mod message_result_tests;

pub fn is_context_window_overflow_error(err: &anyhow::Error) -> bool {
    let lower = err.to_string().to_lowercase();
    [
        "exceeds the context window",
        "context window of this model",
        "maximum context length",
        "context length exceeded",
        "too many tokens",
        "token limit exceeded",
        "prompt is too long",
        "input is too long",
    ]
    .iter()
    .any(|hint| lower.contains(hint))
}

pub fn is_tool_iteration_limit_error(err: &anyhow::Error) -> bool {
    agent_loop::core::errors::is_tool_iteration_limit_error(err)
}

#[cfg(test)]
#[path = "errors_tests.rs"]
mod errors_tests;

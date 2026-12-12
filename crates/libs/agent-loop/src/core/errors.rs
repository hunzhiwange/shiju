#[derive(Debug)]
pub struct ToolLoopCancelled;

impl std::fmt::Display for ToolLoopCancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("tool loop cancelled")
    }
}

impl std::error::Error for ToolLoopCancelled {}

pub fn is_tool_loop_cancelled(err: &anyhow::Error) -> bool {
    err.chain().any(|source| source.is::<ToolLoopCancelled>())
}

pub fn is_tool_iteration_limit_error(err: &anyhow::Error) -> bool {
    err.chain().any(|source| source.to_string().contains("Agent exceeded maximum tool iterations"))
}

#[cfg(test)]
#[path = "errors_tests.rs"]
mod errors_tests;

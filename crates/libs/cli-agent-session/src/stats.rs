#[derive(Default)]
#[cfg(test)]
pub(crate) struct CliStats {
    pub(crate) user_messages: usize,

    pub(crate) assistant_messages: usize,

    pub(crate) tool_events: usize,

    pub(crate) input_tokens: u64,

    pub(crate) output_tokens: u64,
}

#[cfg(test)]
pub(crate) fn build_session_title(
    stats: &CliStats,
    provider_name: &str,
    model_name: &str,
) -> String {
    let total_tokens = stats.input_tokens.saturating_add(stats.output_tokens);

    let context_line = if total_tokens == 0 {
        "Context --".to_string()
    } else {
        format!("Context {total_tokens} tokens")
    };

    format!("Session\n{context_line}\n{provider_name} / {model_name}")
}

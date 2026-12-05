//! CLI 会话统计与标题格式。

/// CLI 会话消息、工具事件与 token 累计计数，默认均为零。
#[derive(Default)]
#[cfg(test)]
pub(crate) struct CliStats {
    /// 用户发送的消息数量
    pub(crate) user_messages: usize,

    /// 助手生成的消息数量
    pub(crate) assistant_messages: usize,

    /// 工具调用事件的总次数
    pub(crate) tool_events: usize,

    /// 输入 token 的累计使用量（来自 LLM API 响应）
    pub(crate) input_tokens: u64,

    /// 输出 token 的累计使用量（来自 LLM API 响应）
    pub(crate) output_tokens: u64,
}

/// 生成包含会话标识、总 token 数及提供商/模型的三行标题。
/// 尚无 token 用量时显示 `Context --`。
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

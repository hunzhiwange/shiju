use super::*;
#[test]
fn is_context_window_overflow_error_matches_known_provider_phrases() {
    assert!(is_context_window_overflow_error(&anyhow::anyhow!("maximum context length reached")));
    assert!(is_context_window_overflow_error(&anyhow::anyhow!("too many tokens")));
    assert!(!is_context_window_overflow_error(&anyhow::anyhow!("ordinary failure")));
}

#[test]
fn is_context_window_overflow_error_matches_every_known_hint_case_insensitively() {
    // 覆盖全部已知提示，并验证不区分大小写匹配（输入使用大写）。
    for phrase in [
        "this prompt EXCEEDS THE CONTEXT WINDOW",
        "CONTEXT WINDOW OF THIS MODEL is 8k",
        "MAXIMUM CONTEXT LENGTH is 4096",
        "CONTEXT LENGTH EXCEEDED by request",
        "TOO MANY TOKENS supplied",
        "TOKEN LIMIT EXCEEDED for model",
        "PROMPT IS TOO LONG to process",
        "the INPUT IS TOO LONG",
    ] {
        assert!(
            is_context_window_overflow_error(&anyhow::anyhow!("{phrase}")),
            "phrase should match: {phrase}"
        );
    }
}

#[test]
fn is_context_window_overflow_error_rejects_empty_and_unrelated_messages() {
    assert!(!is_context_window_overflow_error(&anyhow::anyhow!("")));
    assert!(!is_context_window_overflow_error(&anyhow::anyhow!("network timeout")));
}

#[test]
fn is_tool_iteration_limit_error_delegates_to_agent_loop_detector() {
    assert!(is_tool_iteration_limit_error(&anyhow::anyhow!(
        "Agent exceeded maximum tool iterations (7)"
    )));
    assert!(!is_tool_iteration_limit_error(&anyhow::anyhow!("ordinary failure")));
}

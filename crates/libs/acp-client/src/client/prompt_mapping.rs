use super::*;

pub(super) fn acp_finish_reason(reason: acp::StopReason) -> String {
    match reason {
        acp::StopReason::MaxTokens => "length".to_string(),
        acp::StopReason::MaxTurnRequests => "max_turn_requests".to_string(),
        acp::StopReason::Refusal => "refusal".to_string(),
        acp::StopReason::Cancelled => "cancelled".to_string(),
        _ => "stop".to_string(),
    }
}

pub(super) fn map_usage(usage: &acp::Usage) -> PromptUsage {
    PromptUsage {
        input_tokens: usage.input_tokens as i64,
        output_tokens: usage.output_tokens as i64,
        cached_tokens: usage.cached_read_tokens.unwrap_or_default() as i64,
        reasoning_tokens: usage.thought_tokens.unwrap_or_default() as i64,
    }
}

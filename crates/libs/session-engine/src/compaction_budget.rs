use model_types::ModelLimit;
pub const AUTO_COMPACTION_THRESHOLD_PERCENT: u64 = 90;

pub fn effective_input_window(limit: &ModelLimit) -> u64 {
    model_state::effective_input_window(limit)
}

pub fn compaction_context_window(limit: &ModelLimit) -> u64 {
    if limit.context > 0 {
        limit.context
    } else {
        limit
            .input
            .filter(|input| *input > 0)
            .unwrap_or(model_state::DEFAULT_MODEL_CONTEXT_LIMIT)
    }
}

pub fn summary_output_budget(limit: &ModelLimit) -> u64 {
    let output = if limit.output > 0 {
        limit.output
    } else {
        model_state::DEFAULT_MODEL_OUTPUT_LIMIT
    };
    output.min(20_000).min((compaction_context_window(limit) / 4).max(1))
}

pub fn compaction_input_window(limit: &ModelLimit) -> u64 {
    let context = compaction_context_window(limit);
    let input = limit.input.filter(|input| *input > 0).unwrap_or(context);
    if limit.context == 0 && limit.input.is_some_and(|input| input > 0) {
        input
    } else {
        input.min(context.saturating_sub(summary_output_budget(limit)))
    }
}

pub fn should_compact(input_tokens: u64, limit: &ModelLimit) -> bool {
    let window = compaction_input_window(limit);
    if window == 0 {
        return input_tokens > 0;
    }

    let total = compaction_context_window(limit);
    let threshold = ((u128::from(total) * u128::from(AUTO_COMPACTION_THRESHOLD_PERCENT))
        .div_ceil(100) as u64)
        .min(window);
    input_tokens >= threshold
}

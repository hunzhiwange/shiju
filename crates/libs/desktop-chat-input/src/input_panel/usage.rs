use session_ui_types::{ChatSessionStep, TokenUsage};
#[derive(Clone, Copy)]
pub struct Input<'a> {
 pub steps: &'a [ChatSessionStep], pub usage: &'a TokenUsage,
 pub model: Option<Model>,
}
#[derive(Clone, Copy)]
pub struct Model {
 pub input_limit: u64, pub context_limit: u64, pub cost_input_per_million: f64,
 pub cost_output_per_million: f64, pub limit_is_default: bool,
}

pub fn latest_reported_step(steps: &[ChatSessionStep]) -> Option<&ChatSessionStep> {
    steps.iter().rev().find(|step| step.usage.input_tokens > 0)
}

pub fn get_usage_rate_percent(input: Input<'_>) -> f32 {
    if let Some(info) = &input.model {
        let last_step_input_tokens =
            latest_reported_step(input.steps).map_or(0, |step| step.usage.input_tokens);
        if info.input_limit == 0 {
            return 0.0;
        }
        ((last_step_input_tokens as f64) * 100.0 / (info.input_limit as f64)) as f32
    } else {
        0.0
    }
}

pub fn get_usage_details(input: Input<'_>) -> (i64, i64, f64, i64) {
    let last_step_input_tokens =
        latest_reported_step(input.steps).map_or(0, |step| step.usage.input_tokens);

    let context_limit = input.model.as_ref().map(|i| i.context_limit as i64).unwrap_or(0);

    let (cost_input, cost_output) = input
        .model
        .as_ref()
        .map(|info| (info.cost_input_per_million, info.cost_output_per_million))
        .unwrap_or((0.0, 0.0));

    let total_tokens = input.usage.input_tokens
        + input.usage.output_tokens
        + input.usage.cached_tokens
        + input.usage.reasoning_tokens;

    let estimated_cost = (total_tokens as f64 / 1_000_000.0) * ((cost_input + cost_output) / 2.0);

    (last_step_input_tokens, context_limit, estimated_cost, total_tokens)
}

pub use desktop_chat_view::header_usage::UsageRing;

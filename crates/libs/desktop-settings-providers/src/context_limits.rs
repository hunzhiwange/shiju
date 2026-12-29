use crate::provider_state::CustomProviderModelDraft;
use crate::state::CustomProviderModelModalState;

pub(crate) struct ReducedLimits {
    context: u64,
    input: Option<u64>,
    output: Option<u64>,
}

impl ReducedLimits {
    fn calculate(target: &str, context: &str, input: &str, output: &str) -> Option<Self> {
        let target = target.trim().parse::<u64>().ok()?;
        let context = context.trim().parse::<u64>().ok()?;
        if target < 2 || target >= context {
            return None;
        }
        // Multiply before dividing without overflowing even for u64 configuration values.
        let scale = |value: u64| {
            ((u128::from(value) * u128::from(target)) / u128::from(context)) as u64
        };
        // Empty limits inherit provider defaults. Never turn them into explicit overrides.
        let output = match output.trim() {
            "" => None,
            value => {
                let output = value.parse::<u64>().ok()?;
                if output > context {
                    return None;
                }
                Some(if output == 0 { 0 } else { scale(output).clamp(1, target - 1) })
            }
        };
        let input = match input.trim() {
            "" => None,
            value => {
                let input = value.parse::<u64>().ok()?;
                if input == 0 {
                    return None;
                }
                Some(scale(input.min(context)).clamp(1, target - output.unwrap_or(0)))
            }
        };
        Some(Self { context: target, input, output })
    }

    pub(crate) fn apply(self, context: &mut String, input: &mut String, output: &mut String) {
        *context = self.context.to_string();
        if let Some(value) = self.input {
            *input = value.to_string();
        }
        if let Some(value) = self.output {
            *output = value.to_string();
        }
    }
}

impl CustomProviderModelModalState {
    pub(crate) fn reduced_limits(&self) -> Option<ReducedLimits> {
        ReducedLimits::calculate(
            &self.context_target,
            &self.context_limit,
            &self.input_limit,
            &self.output_limit,
        )
    }
}

impl CustomProviderModelDraft {
    pub(crate) fn reduced_limits(&self, target: &str) -> Option<ReducedLimits> {
        if self.model_id.trim().is_empty() {
            return None;
        }
        ReducedLimits::calculate(target, &self.context_limit, &self.input_limit, &self.output_limit)
    }
}

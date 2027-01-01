use crate::provider_state::CustomProviderModelDraft;
use crate::state::CustomProviderModelModalState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScaledLimits {
    pub(crate) context: u64,
    pub(crate) input: Option<u64>,
    pub(crate) output: Option<u64>,
}

impl ScaledLimits {
    pub(crate) fn calculate(
        target: &str,
        context: &str,
        input: &str,
        output: &str,
        allow_expand: bool,
    ) -> Option<Self> {
        let target = target.trim().parse::<u64>().ok()?;
        let context = context.trim().parse::<u64>().ok()?;
        if context == 0 || target < 2 || target == context || (!allow_expand && target > context) {
            return None;
        }
        // Multiply before dividing without overflowing even for u64 configuration values.
        let scale =
            |value: u64| ((u128::from(value) * u128::from(target)) / u128::from(context)) as u64;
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
    pub(crate) fn scaled_limits(&self) -> Option<ScaledLimits> {
        ScaledLimits::calculate(
            &self.context_target,
            &self.context_limit,
            &self.input_limit,
            &self.output_limit,
            true,
        )
    }

    pub(crate) fn reset_target_limits(&self) -> (&str, &str, &str) {
        match &self.default_limits {
            Some(defaults) => (
                defaults.context_limit.as_str(),
                defaults.input_limit.as_str(),
                defaults.output_limit.as_str(),
            ),
            None => ("", "", ""),
        }
    }

    pub(crate) fn can_reset_limits(&self) -> bool {
        let (default_context, default_input, default_output) = self.reset_target_limits();
        self.context_limit.trim() != default_context
            || self.input_limit.trim() != default_input
            || self.output_limit.trim() != default_output
            || !self.context_target.trim().is_empty()
    }

    pub(crate) fn reset_limits(&mut self) -> bool {
        if !self.can_reset_limits() {
            return false;
        }
        let (context, input, output) = match &self.default_limits {
            Some(defaults) => (
                defaults.context_limit.clone(),
                defaults.input_limit.clone(),
                defaults.output_limit.clone(),
            ),
            None => (String::new(), String::new(), String::new()),
        };
        self.context_limit = context;
        self.input_limit = input;
        self.output_limit = output;
        self.context_target.clear();
        true
    }
}

impl CustomProviderModelDraft {
    pub(crate) fn reduced_limits(&self, target: &str) -> Option<ScaledLimits> {
        if self.model_id.trim().is_empty() {
            return None;
        }
        ScaledLimits::calculate(
            target,
            &self.context_limit,
            &self.input_limit,
            &self.output_limit,
            false,
        )
    }
}

#[cfg(test)]
#[path = "context_limits_tests.rs"]
mod tests;

use super::{SecurityCategory, SecurityValidator, block, looks_unbalanced_shell, raw};
use crate::shell::ast::ParsedCommand;

pub(super) struct EmptyCommandValidator;

impl SecurityValidator for EmptyCommandValidator {
    fn name(&self) -> &str {
        "empty_command"
    }

    fn validate(&self, cmd: &ParsedCommand) -> Vec<crate::shell::security::SecurityFinding> {
        let command = raw(cmd);
        if command.trim().is_empty() {
            return vec![block(
                SecurityCategory::Injection,
                "Command is empty or only contains whitespace",
                Some("Provide a complete shell command"),
            )];
        }
        if looks_unbalanced_shell(command) {
            return vec![block(
                SecurityCategory::Injection,
                "Command has unbalanced quotes or parentheses",
                Some("Close all quotes and grouping operators before execution"),
            )];
        }
        Vec::new()
    }
}
#[cfg(test)]
#[path = "empty_command_tests.rs"]
mod empty_command_tests;

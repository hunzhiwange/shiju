use super::{SecurityCategory, SecurityValidator, block, has_unquoted_newline, raw};
use crate::shell::ast::ParsedCommand;

pub(super) struct NewlineInjectionValidator;

impl SecurityValidator for NewlineInjectionValidator {
    fn name(&self) -> &str {
        "newline_injection"
    }

    fn validate(&self, cmd: &ParsedCommand) -> Vec<crate::shell::security::SecurityFinding> {
        let command = raw(cmd);
        if has_unquoted_newline(command) {
            return vec![block(
                SecurityCategory::Injection,
                "Unquoted newlines or carriage returns can inject additional shell commands",
                Some("Send one command per tool invocation"),
            )];
        }
        Vec::new()
    }
}

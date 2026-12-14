use super::{SecurityCategory, SecurityValidator, block, info, raw, warn};
use crate::shell::ast::ParsedCommand;

pub(super) struct SubstitutionValidator {
    strict: bool,
}

impl SubstitutionValidator {
    pub(super) fn new(strict: bool) -> Self {
        Self { strict }
    }
}

impl SecurityValidator for SubstitutionValidator {
    fn name(&self) -> &str {
        "substitution"
    }

    fn validate(&self, cmd: &ParsedCommand) -> Vec<crate::shell::security::SecurityFinding> {
        let mut findings = Vec::new();
        let command = raw(cmd);
        let has_command_substitution = info(cmd)
            .map(|info| info.has_command_substitution || command.contains('`'))
            .unwrap_or_else(|| command.contains("$(") || command.contains('`'));
        let has_process_substitution = info(cmd)
            .map(|info| info.has_process_substitution)
            .unwrap_or_else(|| command.contains("<(") || command.contains(">("));

        if has_command_substitution {
            findings.push(if self.strict {
                block(
                    SecurityCategory::Injection,
                    "Command substitution is blocked in strict shell validation mode",
                    Some("Expand the command first and pass the literal value"),
                )
            } else {
                warn(
                    SecurityCategory::Injection,
                    "Command substitution detected",
                    Some("Prefer literal arguments over command substitution"),
                )
            });
        }

        if has_process_substitution {
            findings.push(if self.strict {
                block(
                    SecurityCategory::Injection,
                    "Process substitution is blocked in strict shell validation mode",
                    Some("Materialize the intermediate file explicitly instead of using <(...)"),
                )
            } else {
                warn(
                    SecurityCategory::Injection,
                    "Process substitution detected",
                    Some("Use an explicit temporary file or pipe"),
                )
            });
        }

        findings
    }
}

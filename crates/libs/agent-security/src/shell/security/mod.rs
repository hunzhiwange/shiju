use super::ast::{ParsedCommand, parse_command};
use crate::policy::AutonomyLevel;
use config_security::BashValidatorChecksConfig;

pub mod injection;
pub mod obfuscation;
mod validators;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Block,
    Warn,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecurityCategory {
    Injection,
    Obfuscation,
    PrivilegeEscalation,
    DataExfiltration,
    DestructiveOperation,
    UnsafePattern,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityFinding {
    pub severity: Severity,
    pub category: SecurityCategory,
    pub message: String,
    pub suggestion: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SecurityReport {
    pub blocked: bool,
    pub findings: Vec<SecurityFinding>,
}

impl SecurityReport {
    pub fn block_message(&self) -> Option<String> {
        let messages: Vec<&str> = self
            .findings
            .iter()
            .filter(|finding| finding.severity == Severity::Block)
            .map(|finding| finding.message.as_str())
            .collect();
        if messages.is_empty() { None } else { Some(messages.join("; ")) }
    }
}

pub trait SecurityValidator: Send + Sync {
    fn name(&self) -> &str;
    fn validate(&self, cmd: &ParsedCommand) -> Vec<SecurityFinding>;
}

pub struct SecurityPipeline {
    validators: Vec<Box<dyn SecurityValidator>>,
}

impl SecurityPipeline {
    pub fn new(strict: bool) -> Self {
        Self::new_with_quoted_newline_blocking(strict, false)
    }

    pub fn new_with_quoted_newline_blocking(
        strict: bool,
        block_quoted_shell_newlines: bool,
    ) -> Self {
        let validators = BashValidatorChecksConfig {
            quoted_newline: block_quoted_shell_newlines,
            ..Default::default()
        };
        Self::new_with_config(strict, &validators)
    }

    pub fn new_with_config(strict: bool, config: &BashValidatorChecksConfig) -> Self {
        Self { validators: validators::build_validators(strict, config) }
    }

    pub fn for_autonomy(autonomy: AutonomyLevel, allow_unsafe_shell_patterns: bool) -> Self {
        let strict = !allow_unsafe_shell_patterns || autonomy != AutonomyLevel::Full;
        Self::new(strict)
    }

    pub fn validate(&self, cmd: &ParsedCommand) -> SecurityReport {
        let mut findings = Vec::new();
        for validator in &self.validators {
            findings.extend(validator.validate(cmd));
        }
        SecurityReport {
            blocked: findings.iter().any(|finding| finding.severity == Severity::Block),
            findings,
        }
    }

    pub fn validate_command(&self, command: &str) -> SecurityReport {
        if (command.contains("<<'") || command.contains("<<\"")) && !command.contains('\n') {
            return SecurityReport::default();
        }
        if command.contains("<<'") || command.contains("<<\"") {
            let parsed = parse_command(command);
            let mut report = self.validate(&parsed);
            report.findings.retain(|finding| {
                finding.message
                    != "Unquoted heredoc marker allows variable expansion inside the heredoc body"
            });
            report.blocked =
                report.findings.iter().any(|finding| finding.severity == Severity::Block);
            return report;
        }
        let parsed = parse_command(command);
        self.validate(&parsed)
    }
}

#[cfg(test)]
#[path = "validators_tests.rs"]
mod validators_tests;

#[cfg(test)]
#[path = "injection_tests.rs"]
mod injection_tests;

#[cfg(test)]
#[path = "obfuscation_tests.rs"]
mod obfuscation_tests;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;

#[cfg(test)]
mod tests;

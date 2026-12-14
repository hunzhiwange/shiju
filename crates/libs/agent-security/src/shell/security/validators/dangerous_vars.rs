use super::{SecurityCategory, SecurityValidator, block, raw, warn};
use crate::shell::ast::ParsedCommand;
use regex::Regex;
use std::sync::LazyLock;

static BLOCK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        \$BASH_EXECUTION_STRING
        |\$ENV\b
        |\$\{PATH##[^}]+\}
        |\bIFS=
        |\$\{?IFS\}?
    ",
    )
    .expect("valid dangerous vars regex")
});
static WARN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\$(SHLVL|SECONDS)\b").expect("valid fingerprint regex"));

pub(super) struct DangerousVarsValidator;

impl SecurityValidator for DangerousVarsValidator {
    fn name(&self) -> &str {
        "dangerous_vars"
    }

    fn validate(&self, cmd: &ParsedCommand) -> Vec<crate::shell::security::SecurityFinding> {
        let command = raw(cmd);
        let mut findings = Vec::new();
        if BLOCK_RE.is_match(command) {
            findings.push(block(
                SecurityCategory::PrivilegeEscalation,
                "Command references dangerous shell variables or mutates IFS",
                Some("Remove variable-based shell reconfiguration from the command"),
            ));
        }
        if WARN_RE.is_match(command) {
            findings.push(warn(
                SecurityCategory::UnsafePattern,
                "Command inspects shell fingerprinting variables such as SHLVL or SECONDS",
                Some("Avoid environment fingerprinting unless it is required"),
            ));
        }
        findings
    }
}
#[cfg(test)]
#[path = "dangerous_vars_tests.rs"]
mod dangerous_vars_tests;

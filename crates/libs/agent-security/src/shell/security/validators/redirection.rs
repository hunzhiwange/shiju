use super::{SecurityCategory, SecurityValidator, block, redirect_targets, warn};
use crate::shell::ast::{ParsedCommand, RedirectKind};

pub(super) struct RedirectionValidator;

impl SecurityValidator for RedirectionValidator {
    fn name(&self) -> &str {
        "redirection"
    }

    fn validate(&self, cmd: &ParsedCommand) -> Vec<crate::shell::security::SecurityFinding> {
        let mut findings = Vec::new();
        for (kind, target, is_fd_duplicate) in redirect_targets(cmd) {
            if is_fd_duplicate {
                findings.push(warn(
                    SecurityCategory::UnsafePattern,
                    "File descriptor duplication via redirection",
                    Some("Use direct stdout/stderr capture instead of exec-style fd manipulation"),
                ));
                continue;
            }
            if target.starts_with("/etc/")
                || target.starts_with("/proc/")
                || target.starts_with("/sys/")
                || target.starts_with("/root/")
            {
                findings.push(block(
                    SecurityCategory::DataExfiltration,
                    format!("Redirection target points to a sensitive path: {target}"),
                    Some("Redirect into a workspace-relative path instead"),
                ));
                continue;
            }
            if matches!(kind, RedirectKind::Stdout | RedirectKind::StdoutAndStderr)
                && target != "/dev/null"
            {
                findings.push(warn(
                    SecurityCategory::UnsafePattern,
                    format!("Output redirection overwrites an existing file target: {target}"),
                    Some("Use >> for append or capture output through the tool response"),
                ));
            }
        }
        findings
    }
}

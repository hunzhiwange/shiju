use super::*;
use crate::shell::ast::parse_command;
use crate::shell::security::{SecurityValidator, Severity};

fn findings(command: &str) -> Vec<crate::shell::security::SecurityFinding> {
    EmptyCommandValidator.validate(&parse_command(command))
}

#[test]
fn name_is_stable() {
    assert_eq!(EmptyCommandValidator.name(), "empty_command");
}

#[test]
fn blocks_representative_risky_input() {
    let findings = findings("   ");
    assert!(findings.iter().any(|finding| finding.severity == Severity::Block));
}

#[test]
fn allows_representative_plain_input() {
    assert!(findings("echo hi").is_empty());
}

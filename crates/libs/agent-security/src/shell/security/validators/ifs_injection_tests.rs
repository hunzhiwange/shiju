use super::*;
use crate::shell::ast::parse_command;
use crate::shell::security::{SecurityValidator, Severity};

fn findings(command: &str) -> Vec<crate::shell::security::SecurityFinding> {
    IfsInjectionValidator.validate(&parse_command(command))
}

#[test]
fn name_is_stable() {
    assert_eq!(IfsInjectionValidator.name(), "ifs_injection");
}

#[test]
fn blocks_representative_risky_input() {
    let findings = findings("IFS=/; echo test");
    assert!(findings.iter().any(|finding| finding.severity == Severity::Block));
}

#[test]
fn allows_representative_plain_input() {
    assert!(findings("echo test").is_empty());
}

use super::{SecurityCategory, SecurityFinding, SecurityReport, Severity};

pub fn injection_findings(report: &SecurityReport) -> Vec<&SecurityFinding> {
    report
        .findings
        .iter()
        .filter(|finding| {
            finding.category == SecurityCategory::Injection
                || finding.category == SecurityCategory::PrivilegeEscalation
        })
        .collect()
}

pub fn has_blocking_injection(report: &SecurityReport) -> bool {
    injection_findings(report).into_iter().any(|finding| finding.severity == Severity::Block)
}

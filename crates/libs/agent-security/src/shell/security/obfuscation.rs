use super::{SecurityCategory, SecurityFinding, SecurityReport, Severity};

pub fn obfuscation_findings(report: &SecurityReport) -> Vec<&SecurityFinding> {
    report
        .findings
        .iter()
        .filter(|finding| finding.category == SecurityCategory::Obfuscation)
        .collect()
}

pub fn has_blocking_obfuscation(report: &SecurityReport) -> bool {
    obfuscation_findings(report).into_iter().any(|finding| finding.severity == Severity::Block)
}

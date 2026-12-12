#[derive(Debug, Clone, Default)]
pub struct SkillAuditReport {
    pub files_scanned: usize,
    pub findings: Vec<String>,
}

impl SkillAuditReport {
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }

    pub fn summary(&self) -> String {
        self.findings.join("; ")
    }
}
#[cfg(test)]
#[path = "report_tests.rs"]
mod report_tests;

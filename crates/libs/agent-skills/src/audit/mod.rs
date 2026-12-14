use anyhow::{Context, Result, bail};
use std::path::Path;
use config_skills::SkillSecurityConfig;

mod manifest;
mod markdown;
mod report;
mod risk;
mod scan;
mod support;

pub use report::SkillAuditReport;

use self::markdown::audit_markdown_file;
use self::scan::{audit_path, collect_paths_depth_first};

pub(crate) const MAX_TEXT_FILE_BYTES: u64 = 512 * 1024;

pub fn audit_skill_directory(skill_dir: &Path) -> Result<SkillAuditReport> {
    audit_skill_directory_with_security(skill_dir, &SkillSecurityConfig::default())
}

pub fn audit_skill_directory_with_security(
    skill_dir: &Path,
    security: &SkillSecurityConfig,
) -> Result<SkillAuditReport> {
    if !skill_dir.exists() {
        bail!("Skill source does not exist: {}", skill_dir.display());
    }
    if !skill_dir.is_dir() {
        bail!("Skill source must be a directory: {}", skill_dir.display());
    }

    let canonical_root = skill_dir
        .canonicalize()
        .with_context(|| format!("failed to canonicalize {}", skill_dir.display()))?;
    let mut report = SkillAuditReport::default();

    let has_manifest =
        canonical_root.join("SKILL.md").is_file() || canonical_root.join("SKILL.toml").is_file();
    if security.require_manifest && !has_manifest {
        report.findings.push(
            "Skill root must include SKILL.md or SKILL.toml for deterministic auditing."
                .to_string(),
        );
    }

    for path in collect_paths_depth_first(&canonical_root)? {
        report.files_scanned += 1;
        audit_path(&canonical_root, &path, security, &mut report)?;
    }

    Ok(report)
}

pub fn audit_open_skill_markdown(path: &Path, repo_root: &Path) -> Result<SkillAuditReport> {
    audit_open_skill_markdown_with_security(path, repo_root, &SkillSecurityConfig::default())
}

pub fn audit_open_skill_markdown_with_security(
    path: &Path,
    repo_root: &Path,
    security: &SkillSecurityConfig,
) -> Result<SkillAuditReport> {
    if !path.exists() {
        bail!("Open-skill markdown not found: {}", path.display());
    }
    let canonical_repo = repo_root
        .canonicalize()
        .with_context(|| format!("failed to canonicalize {}", repo_root.display()))?;
    let canonical_path = path
        .canonicalize()
        .with_context(|| format!("failed to canonicalize {}", path.display()))?;
    if !canonical_path.starts_with(&canonical_repo) {
        bail!("Open-skill markdown escapes repository root: {}", path.display());
    }

    let mut report = SkillAuditReport { files_scanned: 1, findings: Vec::new() };
    audit_markdown_file(&canonical_repo, &canonical_path, security, &mut report)?;
    Ok(report)
}

#[cfg(test)]
use self::markdown::is_cross_skill_reference;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

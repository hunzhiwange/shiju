use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use config_skills::SkillSecurityConfig;

use super::MAX_TEXT_FILE_BYTES;
use super::manifest::audit_manifest_file;
use super::markdown::{audit_markdown_file, audit_markdown_resource_file};
use super::report::SkillAuditReport;
use super::support::{
    is_markdown_file, is_toml_file, is_unsupported_script_file, relative_display,
};

pub(super) fn collect_paths_depth_first(root: &Path) -> Result<Vec<PathBuf>> {
    let mut stack = vec![root.to_path_buf()];
    let mut out = Vec::new();

    while let Some(current) = stack.pop() {
        out.push(current.clone());

        if !fs::symlink_metadata(&current)?.is_dir() {
            continue;
        }

        let mut children = Vec::new();
        for entry in fs::read_dir(&current)
            .with_context(|| format!("failed to read directory {}", current.display()))?
        {
            let entry = entry?;
            children.push(entry.path());
        }

        children.sort();
        for child in children.into_iter().rev() {
            stack.push(child);
        }
    }

    Ok(out)
}

pub(super) fn audit_path(
    root: &Path,
    path: &Path,
    security: &SkillSecurityConfig,
    report: &mut SkillAuditReport,
) -> Result<()> {
    let metadata = fs::symlink_metadata(path)
        .with_context(|| format!("failed to read metadata for {}", path.display()))?;
    let rel = relative_display(root, path);

    if metadata.file_type().is_symlink() {
        if security.reject_symlinks {
            report.findings.push(format!("{rel}: symlinks are not allowed in installed skills."));
        }
        return Ok(());
    }

    if metadata.is_dir() {
        return Ok(());
    }

    if security.reject_script_files && is_unsupported_script_file(path) {
        report
            .findings
            .push(format!("{rel}: script-like files are blocked by skill security policy."));
    }

    if security.reject_oversized_text_files
        && metadata.len() > MAX_TEXT_FILE_BYTES
        && (is_markdown_file(path) || is_toml_file(path))
    {
        report.findings.push(format!(
            "{rel}: file is too large for static audit (>{MAX_TEXT_FILE_BYTES} bytes)."
        ));
        return Ok(());
    }

    if is_skill_entry_markdown(path) {
        audit_markdown_file(root, path, security, report)?;
    } else if is_markdown_file(path) {
        audit_markdown_resource_file(root, path, security, report)?;
    } else if is_toml_file(path) {
        audit_manifest_file(root, path, security, report)?;
    }

    Ok(())
}

fn is_skill_entry_markdown(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("SKILL.md"))
}
#[cfg(test)]
#[path = "scan_tests.rs"]
mod scan_tests;

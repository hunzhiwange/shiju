use crate::audit;
use crate::policy::{
    ensure_source_domain_trust, load_or_init_skill_download_policy, resolve_skill_source_alias,
};
use crate::source::{
    is_skills_sh_source, normalize_skills_sh_dir_name, parse_skills_sh_source,
};
use anyhow::{Context, Result};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use config_skills::SkillSecurityConfig;

pub use skill_core::install::ensure_builtin_preloaded_skills;

#[cfg(not(target_arch = "wasm32"))]
pub fn install_skill_from_source(
    source: &str,
    skills_path: &Path,
    security: &SkillSecurityConfig,
) -> Result<InstallResult> {
    let mut download_policy = load_or_init_skill_download_policy(skills_path)?;

    let source = source.trim().to_string();
    if source.is_empty() {
        anyhow::bail!("skill source must not be empty");
    }

    let resolved_source = resolve_skill_source_alias(&source, &download_policy);
    if resolved_source != source {
        println!("  Using configured alias '{source}' -> {resolved_source}");
    }

    ensure_source_domain_trust(&resolved_source, &mut download_policy, skills_path)?;

    if is_skills_sh_source(&resolved_source) {
        let (installed_dir, files_scanned) =
            install_skills_sh_source(&resolved_source, skills_path, security)
                .with_context(|| format!("failed to install skills.sh skill: {resolved_source}"))?;
        return Ok(InstallResult::SkillsSh { installed_dir, files_scanned });
    }

    if is_git_source(&resolved_source) {
        let (installed_dir, files_scanned) =
            install_git_skill_source(&resolved_source, skills_path, security).with_context(
                || format!("failed to install git skill source: {resolved_source}"),
            )?;
        return Ok(InstallResult::Git { installed_dir, files_scanned });
    }

    let (installed_dir, files_scanned) =
        install_local_skill_source(&resolved_source, skills_path, security)
            .with_context(|| format!("failed to install local skill source: {resolved_source}"))?;
    Ok(InstallResult::Local { installed_dir, files_scanned })
}

#[cfg(target_arch = "wasm32")]
pub fn install_skill_from_source(
    _source: &str,
    _skills_path: &Path,
    _security: &SkillSecurityConfig,
) -> Result<InstallResult> {
    anyhow::bail!("Skill installation is not supported on Web/WASM");
}

pub enum InstallResult {
    SkillsSh { installed_dir: PathBuf, files_scanned: usize },
    Git { installed_dir: PathBuf, files_scanned: usize },
    Local { installed_dir: PathBuf, files_scanned: usize },
}

pub fn is_git_source(source: &str) -> bool {
    (is_git_scheme_source(source, "https://") && source.ends_with(".git"))
        || (is_git_scheme_source(source, "http://") && source.ends_with(".git"))
        || is_git_scheme_source(source, "ssh://")
        || is_git_scheme_source(source, "git://")
        || is_git_scp_source(source)
}

fn is_git_scheme_source(source: &str, scheme: &str) -> bool {
    let Some(rest) = source.strip_prefix(scheme) else {
        return false;
    };

    if rest.is_empty() || rest.starts_with('/') {
        return false;
    }

    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !host.is_empty()
}

fn is_git_scp_source(source: &str) -> bool {

    let Some((user_host, remote_path)) = source.split_once(':') else {
        return false;
    };

    if remote_path.is_empty() {
        return false;
    }

    if source.contains("://") {
        return false;
    }

    let Some((user, host)) = user_host.split_once('@') else {
        return false;
    };

    !user.is_empty()
        && !host.is_empty()
        && !user.contains('/')
        && !user.contains('\\')
        && !host.contains('/')
        && !host.contains('\\')
}

#[cfg(not(target_arch = "wasm32"))]
fn snapshot_skill_children(skills_path: &Path) -> Result<HashSet<PathBuf>> {
    let mut paths = HashSet::new();
    for entry in std::fs::read_dir(skills_path)? {
        let entry = entry?;
        paths.insert(entry.path());
    }
    Ok(paths)
}

#[cfg(not(target_arch = "wasm32"))]
fn detect_newly_installed_directory(
    skills_path: &Path,
    before: &HashSet<PathBuf>,
) -> Result<PathBuf> {
    let mut created = Vec::new();

    for entry in std::fs::read_dir(skills_path)? {
        let entry = entry?;
        let path = entry.path();
        if !before.contains(&path) && path.is_dir() {
            created.push(path);
        }
    }

    match created.len() {
        1 => Ok(created.remove(0)),
        0 => anyhow::bail!(
            "Unable to determine installed skill directory after clone (no new directory found)"
        ),
        _ => anyhow::bail!(
            "Unable to determine installed skill directory after clone (multiple new directories found)"
        ),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn enforce_skill_security_audit(
    skill_path: &Path,
    security: &SkillSecurityConfig,
) -> Result<audit::SkillAuditReport> {
    let report = audit::audit_skill_directory_with_security(skill_path, security)?;

    if report.is_clean() {
        return Ok(report);
    }

    anyhow::bail!("Skill security audit failed: {}", report.summary());
}

#[cfg(not(target_arch = "wasm32"))]
fn remove_git_metadata(skill_path: &Path) -> Result<()> {
    let git_dir = skill_path.join(".git");
    if git_dir.exists() {
        std::fs::remove_dir_all(&git_dir)
            .with_context(|| format!("failed to remove {}", git_dir.display()))?;
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn copy_dir_recursive_secure(src: &Path, dest: &Path) -> Result<()> {
    copy_filtered_skill_dir(src, dest, &|_| true)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn copy_filtered_skill_dir(
    src: &Path,
    dest: &Path,
    include: &impl Fn(&std::ffi::OsStr) -> bool,
) -> Result<()> {
    let src_meta = std::fs::symlink_metadata(src)
        .with_context(|| format!("failed to read metadata for {}", src.display()))?;

    if src_meta.file_type().is_symlink() {
        anyhow::bail!("Refusing to copy symlinked skill source path: {}", src.display());
    }

    if !src_meta.is_dir() {
        anyhow::bail!("Skill source must be a directory: {}", src.display());
    }

    std::fs::create_dir_all(dest)
        .with_context(|| format!("failed to create destination {}", dest.display()))?;

    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        if !include(&entry.file_name()) {
            continue;
        }
        let src_path = entry.path();
        let dest_path = dest.join(entry.file_name());
        let metadata = std::fs::symlink_metadata(&src_path)
            .with_context(|| format!("failed to read metadata for {}", src_path.display()))?;

        if metadata.file_type().is_symlink() {
            anyhow::bail!("Refusing to copy symlink within skill source: {}", src_path.display());
        }

        if metadata.is_dir() {
            copy_filtered_skill_dir(&src_path, &dest_path, include)?;
        } else if metadata.is_file() {
            std::fs::copy(&src_path, &dest_path).with_context(|| {
                format!(
                    "failed to copy skill file from {} to {}",
                    src_path.display(),
                    dest_path.display()
                )
            })?;
        }
    }

    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn install_local_skill_source(
    source: &str,
    skills_path: &Path,
    security: &SkillSecurityConfig,
) -> Result<(PathBuf, usize)> {
    let source_path = PathBuf::from(source);

    if !source_path.exists() {
        anyhow::bail!("Source path does not exist: {source}");
    }

    let source_path = source_path
        .canonicalize()
        .with_context(|| format!("failed to canonicalize source path {source}"))?;

    let _ = enforce_skill_security_audit(&source_path, security)?;

    let name = source_path.file_name().context("Source path must include a directory name")?;
    let dest = skills_path.join(name);

    if dest.exists() {
        anyhow::bail!("Destination skill already exists: {}", dest.display());
    }

    if let Err(err) = copy_dir_recursive_secure(&source_path, &dest) {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(err);
    }

    match enforce_skill_security_audit(&dest, security) {
        Ok(report) => Ok((dest, report.files_scanned)),
        Err(err) => {
            let _ = std::fs::remove_dir_all(&dest);
            Err(err)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn install_git_skill_source(
    source: &str,
    skills_path: &Path,
    security: &SkillSecurityConfig,
) -> Result<(PathBuf, usize)> {
    let before = snapshot_skill_children(skills_path)?;

    let output = git_std_command()
        .args(["clone", "--depth", "1", source])
        .current_dir(skills_path)
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("Git clone failed: {stderr}");
    }

    let installed_dir = detect_newly_installed_directory(skills_path, &before)?;

    remove_git_metadata(&installed_dir)?;

    match enforce_skill_security_audit(&installed_dir, security) {
        Ok(report) => Ok((installed_dir, report.files_scanned)),
        Err(err) => {
            let _ = std::fs::remove_dir_all(&installed_dir);
            Err(err)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn install_skills_sh_source(
    source: &str,
    skills_path: &Path,
    security: &SkillSecurityConfig,
) -> Result<(PathBuf, usize)> {
    let parsed = parse_skills_sh_source(source).ok_or_else(|| {
        anyhow::anyhow!(
            "invalid skills.sh source '{source}': expected https://skills.sh/<owner>/<repo>/<skill>"
        )
    })?;

    let repo_url = parsed.github_repo_url();

    let checkout_root = tempfile::tempdir().context("failed to create temporary checkout dir")?;
    let checkout_dir = checkout_root.path().join("repo");

    let output =
        git_std_command().args(["clone", "--depth", "1", &repo_url]).arg(&checkout_dir).output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("failed to clone skills.sh repository {repo_url}: {stderr}");
    }

    let candidate_paths =
        [checkout_dir.join("skills").join(&parsed.skill), checkout_dir.join(&parsed.skill)];

    let source_dir = candidate_paths
        .iter()
        .find(|candidate| {
            let candidate = candidate.as_path();
            candidate.join("SKILL.md").exists() || candidate.join("SKILL.toml").exists()
        })
        .cloned()
        .ok_or_else(|| {
            anyhow::anyhow!(
                "could not locate skill '{}' in repository {} (checked skills/{}/ and {}/)",
                parsed.skill,
                repo_url,
                parsed.skill,
                parsed.skill
            )
        })?;

    let normalized_name = normalize_skills_sh_dir_name(&parsed.skill);
    if normalized_name.is_empty() {
        anyhow::bail!("invalid skill name '{}' derived from skills.sh URL: {source}", parsed.skill);
    }

    let dest = skills_path.join(&normalized_name);
    if dest.exists() {
        anyhow::bail!("Destination skill already exists: {}", dest.display());
    }

    if let Err(err) = copy_dir_recursive_secure(&source_dir, &dest) {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(err);
    }

    let meta = serde_json::json!({
        "slug": format!("{}/{}", parsed.owner, parsed.skill),
        "version": "skills.sh",
        "ownerId": parsed.owner,
        "source": source,
    });

    if let Err(err) = std::fs::write(
        dest.join("_meta.json"),
        serde_json::to_vec_pretty(&meta).context("failed to serialize skills.sh metadata")?,
    ) {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(err).context("failed to persist skills.sh metadata");
    }

    match enforce_skill_security_audit(&dest, security) {
        Ok(report) => Ok((dest, report.files_scanned)),
        Err(err) => {
            let _ = std::fs::remove_dir_all(&dest);
            Err(err)
        }
    }
}
use shell_command::git_std_command;
#[cfg(test)]
#[path = "installer_tests.rs"]
mod installer_tests;

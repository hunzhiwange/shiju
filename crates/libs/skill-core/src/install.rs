use crate::audit;
#[cfg(not(target_arch = "wasm32"))]
use crate::{bundled::install_bundled_skill, constants::DEFAULT_PRELOADED_SKILL_SOURCES};
#[cfg(all(test, not(target_arch = "wasm32")))]
use crate::constants::BUILTIN_PRELOADED_SKILLS;
use crate::loader::load_skills_full_with_config;
use crate::policy::{
    ensure_source_domain_trust, load_or_init_skill_download_policy, resolve_skill_source_alias,
};
use crate::prompt::skills_dir;
use crate::source::{
    is_skills_sh_source, normalize_skills_sh_dir_name, parse_skills_sh_source,
};
use crate::types::{SkillCommands, SkillRuntimeConfig};
use anyhow::{Context, Result};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use config_skills::SkillSecurityConfig;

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
fn enforce_skill_security_audit(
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
fn copy_dir_recursive_secure(src: &Path, dest: &Path) -> Result<()> {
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
        let src_path = entry.path();
        let dest_path = dest.join(entry.file_name());
        let metadata = std::fs::symlink_metadata(&src_path)
            .with_context(|| format!("failed to read metadata for {}", src_path.display()))?;

        if metadata.file_type().is_symlink() {
            anyhow::bail!("Refusing to copy symlink within skill source: {}", src_path.display());
        }

        if metadata.is_dir() {
            copy_dir_recursive_secure(&src_path, &dest_path)?;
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

#[cfg(not(target_arch = "wasm32"))]
pub fn ensure_builtin_preloaded_skills(skills_path: &Path) -> Result<()> {
    for (skill_id, source) in DEFAULT_PRELOADED_SKILL_SOURCES {
        install_bundled_skill(skills_path, skill_id, Some(source))?;
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub fn ensure_builtin_preloaded_skills(_skills_path: &Path) -> Result<()> {
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn init_skills_dir(workspace_dir: &Path) -> Result<()> {
    let dir = skills_dir(workspace_dir);
    std::fs::create_dir_all(&dir)?;

    let readme = dir.join("README.md");
    if !readme.exists() {
        std::fs::write(
            &readme,
            "# VibeWindow Skills\n\n\
             Each subdirectory is a skill. Create a `SKILL.toml` or `SKILL.md` file inside.\n\n\
             ## SKILL.toml format\n\n\
             ```toml\n\
             [skill]\n\
             name = \"my-skill\"\n\
             description = \"What this skill does\"\n\
             version = \"0.1.0\"\n\
             author = \"your-name\"\n\
             tags = [\"productivity\", \"automation\"]\n\n\
             [[tools]]\n\
             name = \"my_tool\"\n\
             description = \"What this tool does\"\n\
             kind = \"shell\"\n\
             command = \"echo hello\"\n\
             ```\n\n\
             ## SKILL.md format (simpler)\n\n\
             Just write a markdown file with instructions for the agent.\n\
             The agent will read it and follow the instructions.\n\n\
             ## Installing community skills\n\n\
             ```bash\n\
             shiju skills install <source>\n\
             shiju skills list\n\
             ```\n",
        )?;
    }

    ensure_builtin_preloaded_skills(&dir)?;

    let _ = load_or_init_skill_download_policy(&dir)?;

    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub fn init_skills_dir(_workspace_dir: &Path) -> Result<()> {
    Ok(())
}

pub(crate) fn is_git_source(source: &str) -> bool {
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

#[allow(clippy::too_many_lines)]
#[cfg(not(target_arch = "wasm32"))]
pub fn handle_command(command: SkillCommands, config: &SkillRuntimeConfig) -> Result<()> {
    let workspace_dir = &config.workspace_dir;
    let security = SkillSecurityConfig::default();
    match command {
        SkillCommands::List => {
            let skills = load_skills_full_with_config(workspace_dir, config);
            if skills.is_empty() {
                println!("No skills installed.");
                println!();
                println!(
                    "  Create one: mkdir -p {}",
                    workspace_dir.join("skills").join("my-skill").display()
                );
                println!(
                    "              echo '# My Skill' > {}",
                    workspace_dir.join("skills").join("my-skill").join("SKILL.md").display()
                );
                println!();
                println!("  Or install: shiju skills install <source>");
            } else {
                println!("Installed skills ({}):", skills.len());
                println!();
                for skill in &skills {
                    println!(
                        "  {} v{} — {}",
                        skill.name,
                        skill.version,
                        skill.description
                    );
                    if !skill.tools.is_empty() {
                        println!(
                            "    Tools: {}",
                            skill
                                .tools
                                .iter()
                                .map(|t| t.name.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        );
                    }
                    if !skill.tags.is_empty() {
                        println!("    Tags:  {}", skill.tags.join(", "));
                    }
                }
            }
            println!();
            Ok(())
        }

        SkillCommands::Audit { source } => {
            let source_path = PathBuf::from(&source);
            let target = if source_path.exists() {
                source_path
            } else {
                skills_dir(workspace_dir).join(&source)
            };

            if !target.exists() {
                anyhow::bail!("Skill source or installed skill not found: {source}");
            }

            let report = audit::audit_skill_directory_with_security(&target, &security)?;
            if report.is_clean() {
                println!(
                    "  ✓ Skill audit passed for {} ({} files scanned).",
                    target.display(),
                    report.files_scanned
                );
                return Ok(());
            }

            println!("  ✗ Skill audit failed for {}", target.display());
            for finding in report.findings {
                println!("    - {finding}");
            }
            anyhow::bail!("Skill audit failed.");
        }

        SkillCommands::Install { source } => {
            println!("Installing skill from: {source}");

            init_skills_dir(workspace_dir)?;
            let skills_path = skills_dir(workspace_dir);

            let mut download_policy = load_or_init_skill_download_policy(&skills_path)?;
            let source = source.trim().to_string();

            let resolved_source = resolve_skill_source_alias(&source, &download_policy);
            if resolved_source != source {
                println!("  Using configured alias '{source}' -> {resolved_source}");
            }

            ensure_source_domain_trust(&resolved_source, &mut download_policy, &skills_path)?;

            if is_skills_sh_source(&resolved_source) {
                let (installed_dir, files_scanned) =
                    install_skills_sh_source(&resolved_source, &skills_path, &security)
                        .with_context(|| {
                            format!("failed to install skills.sh skill: {resolved_source}")
                        })?;
                println!(
                    "  ✓ Skill installed from skills.sh: {} ({} files scanned)",
                    installed_dir.display(),
                    files_scanned
                );
            } else if is_git_source(&resolved_source) {
                let (installed_dir, files_scanned) =
                    install_git_skill_source(&resolved_source, &skills_path, &security)
                        .with_context(|| {
                            format!("failed to install git skill source: {resolved_source}")
                        })?;
                println!(
                    "  ✓ Skill installed and audited: {} ({} files scanned)",
                    installed_dir.display(),
                    files_scanned
                );
            } else {
                let (dest, files_scanned) =
                    install_local_skill_source(&resolved_source, &skills_path, &security)
                        .with_context(|| {
                            format!("failed to install local skill source: {resolved_source}")
                        })?;
                println!(
                    "  ✓ Skill installed and audited: {} ({} files scanned)",
                    dest.display(),
                    files_scanned
                );
            }

            println!("  Security audit completed successfully.");
            Ok(())
        }

        SkillCommands::Remove { name } => {
            if name.contains("..") || name.contains('/') || name.contains('\\') {
                anyhow::bail!("Invalid skill name: {name}");
            }

            let skill_path = skills_dir(workspace_dir).join(&name);

            let canonical_skills = skills_dir(workspace_dir)
                .canonicalize()
                .unwrap_or_else(|_| skills_dir(workspace_dir));
            if let Ok(canonical_skill) = skill_path.canonicalize()
                && !canonical_skill.starts_with(&canonical_skills) {
                    anyhow::bail!("Skill path escapes skills directory: {name}");
                }

            if !skill_path.exists() {
                anyhow::bail!("Skill not found: {name}");
            }

            std::fs::remove_dir_all(&skill_path)?;
            println!("  ✓ Skill '{}' removed.", name);
            Ok(())
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub fn handle_command(_command: SkillCommands, _config: &SkillRuntimeConfig) -> Result<()> {
    anyhow::bail!("Skill CLI commands are not supported on Web/WASM");
}
use shell_command::git_std_command;
#[cfg(test)]
#[path = "install_tests.rs"]
mod install_tests;

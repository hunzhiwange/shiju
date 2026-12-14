#[cfg(not(target_arch = "wasm32"))]
use anyhow::Result;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use config_skills::SkillSecurityConfig;

#[cfg(not(target_arch = "wasm32"))]
pub fn audit_skill(source: String, skills_path: &Path, security: &SkillSecurityConfig) -> Result<()> {
    let source_path = PathBuf::from(&source);

    let target = if source_path.exists() {
        source_path
    } else {
        skills_path.join(&source)
    };

    if !target.exists() {
        anyhow::bail!("Skill source or installed skill not found: {source}");
    }

    let report = crate::audit::audit_skill_directory_with_security(&target, security)?;

    if report.is_clean() {
        println!(
            "  {} Skill audit passed for {} ({} files scanned).",
            console::style("✓").green().bold(),
            target.display(),
            report.files_scanned
        );
        return Ok(());
    }

    println!(
        "  {} Skill audit failed for {}",
        console::style("✗").red().bold(),
        target.display()
    );
    for finding in report.findings {
        println!("    - {finding}");
    }
    anyhow::bail!("Skill audit failed.");
}

#[cfg(not(target_arch = "wasm32"))]
pub fn remove_skill(name: String, skills_path: &Path) -> Result<()> {
    if name.contains("..") || name.contains('/') || name.contains('\\') {
        anyhow::bail!("Invalid skill name: {name}");
    }

    let skill_path = skills_path.join(&name);

    let canonical_skills =
        skills_path.canonicalize().unwrap_or_else(|_| skills_path.to_path_buf());
    if let Ok(canonical_skill) = skill_path.canonicalize() {
        if !canonical_skill.starts_with(&canonical_skills) {
            anyhow::bail!("Skill path escapes skills directory: {name}");
        }
    }

    if !skill_path.exists() {
        anyhow::bail!("Skill not found: {name}");
    }

    std::fs::remove_dir_all(&skill_path)?;
    println!("  {} Skill '{}' removed.", console::style("✓").green().bold(), name);
    Ok(())
}

pub struct SkillListEntry<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub description: &'a str,
    pub tools: Vec<&'a str>,
    pub tags: &'a [String],
}

#[cfg(not(target_arch = "wasm32"))]
pub fn print_skill_list(workspace_dir: &Path, skills: &[SkillListEntry<'_>]) -> Result<()> {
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

        for skill in skills {
            println!(
                "  {} {} — {}",
                console::style(&skill.name).white().bold(),
                console::style(format!("v{}", skill.version)).dim(),
                skill.description
            );

            if !skill.tools.is_empty() {
                println!(
                    "    Tools: {}",
                    skill.tools.join(", ")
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

#[cfg(not(target_arch = "wasm32"))]
pub fn install_skill(
    source: &str,
    skills_path: &Path,
    initialize: impl FnOnce() -> Result<()>,
    install: impl FnOnce(&str, &Path) -> Result<()>,
) -> Result<()> {
    println!("Installing skill from: {source}");
    initialize()?;
    std::fs::create_dir_all(skills_path).map_err(|err| {
        anyhow::anyhow!("failed to create {}: {err}", skills_path.display())
    })?;
    install(source, skills_path)?;
    println!("  Security audit completed successfully.");
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn print_install_success(message: &str, installed_dir: &Path, files_scanned: usize) {
    println!(
        "  {} {message}: {} ({} files scanned)",
        console::style("✓").green().bold(),
        installed_dir.display(),
        files_scanned
    );
}

#[cfg(not(target_arch = "wasm32"))]
pub fn handle_command(
    command: skill_core::types::SkillCommands,
    workspace_dir: &std::path::Path,
    config: &config_skills::SkillsConfig,
    plugin_skills: impl FnOnce(crate::types::SkillLoadMode) -> Vec<crate::Skill>,
) -> anyhow::Result<()> {

    match command {
        skill_core::types::SkillCommands::List => {
            let skills = crate::catalog::load_skills_with_config(workspace_dir, config, true, plugin_skills);

            let entries = skills.iter().map(|skill| SkillListEntry {
                name: &skill.name,
                version: &skill.version,
                description: &skill.description,
                tools: skill.tools.iter().map(|tool| tool.name.as_str()).collect(),
                tags: &skill.tags,
            }).collect::<Vec<_>>();
            print_skill_list(workspace_dir, &entries)
        }

        skill_core::types::SkillCommands::Audit { source } => {
            audit_skill(
                source,
                &crate::local_sources::workspace_skills_dir(workspace_dir),
                &config.security,
            )
        }

        skill_core::types::SkillCommands::Install { source } => {
            let skills_path = crate::local_sources::workspace_skills_dir(workspace_dir);
            install_skill(
                &source,
                &skills_path,
                || crate::init::init_skills_dir(workspace_dir),
                |source, path| {
                    let result = crate::installer::install_skill_from_source(source, path, &config.security)?;
                    print_install_result(result);
                    Ok(())
                },
            )
        }

        skill_core::types::SkillCommands::Remove { name } => {
            remove_skill(
                name,
                &crate::local_sources::workspace_skills_dir(workspace_dir),
            )
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn print_install_result(install_result: crate::installer::InstallResult) {
    let (message, installed_dir, files_scanned) = match install_result {
        crate::installer::InstallResult::SkillsSh { installed_dir, files_scanned } =>
            ("Skill installed from skills.sh", installed_dir, files_scanned),
        crate::installer::InstallResult::Git { installed_dir, files_scanned } =>
            ("Skill installed and audited", installed_dir, files_scanned),
        crate::installer::InstallResult::Local { installed_dir, files_scanned } =>
            ("Skill installed and audited", installed_dir, files_scanned),
    };
    print_install_success(message, &installed_dir, files_scanned);
}


#[cfg(target_arch = "wasm32")]
pub fn handle_command(
    _command: skill_core::types::SkillCommands,
    _workspace: &std::path::Path,
    _config: &config_skills::SkillsConfig,
    _plugins: impl FnOnce(crate::types::SkillLoadMode) -> Vec<crate::Skill>,
) -> anyhow::Result<()> {
    anyhow::bail!("Skill commands are not supported on WASM")
}

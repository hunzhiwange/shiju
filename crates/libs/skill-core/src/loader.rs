use crate::audit;
use crate::types::{
    Skill, SkillLoadMode, SkillManifest, SkillMetadataManifest, SkillRuntimeConfig,
};
use anyhow::Result;
use std::io::BufRead;
use std::path::Path;
use config_skills::SkillSecurityConfig;

pub fn load_skills(workspace_dir: &Path) -> Vec<Skill> {
    load_workspace_skills(workspace_dir, SkillLoadMode::Full, &SkillSecurityConfig::default())
}

pub fn load_skills_with_config(workspace_dir: &Path, config: &SkillRuntimeConfig) -> Vec<Skill> {
    load_workspace_skills(
        workspace_dir,
        SkillLoadMode::from_prompt_mode(config.skills.prompt_injection_mode),
        &SkillSecurityConfig::default(),
    )
}

pub fn load_skills_full_with_config(
    workspace_dir: &Path,
    _config: &SkillRuntimeConfig,
) -> Vec<Skill> {
    load_workspace_skills(workspace_dir, SkillLoadMode::Full, &SkillSecurityConfig::default())
}

fn load_workspace_skills(
    workspace_dir: &Path,
    load_mode: SkillLoadMode,
    security: &SkillSecurityConfig,
) -> Vec<Skill> {
    let skills_dir = workspace_dir.join("skills");
    load_skills_from_directory(&skills_dir, load_mode, security)
}

fn load_skills_from_directory(
    skills_dir: &Path,
    load_mode: SkillLoadMode,
    security: &SkillSecurityConfig,
) -> Vec<Skill> {
    if !skills_dir.exists() {
        return Vec::new();
    }

    let mut skills = Vec::new();

    let Ok(entries) = std::fs::read_dir(skills_dir) else {
        return skills;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }

        match audit::audit_skill_directory_with_security(&path, security) {
            Ok(report) if report.is_clean() => {}
            Ok(report) => {
                tracing::warn!(
                    "skipping insecure skill directory {}: {}",
                    path.display(),
                    report.summary()
                );
                continue;
            }
            Err(err) => {
                tracing::warn!("skipping unauditable skill directory {}: {err}", path.display());
                continue;
            }
        }

        let manifest_path = path.join("SKILL.toml");
        let md_path = path.join("SKILL.md");

        if manifest_path.exists() {
            if let Ok(skill) = load_skill_toml(&manifest_path, load_mode) {
                skills.push(skill);
            }
        } else if md_path.exists() {
            if let Ok(skill) = load_skill_md(&md_path, &path, load_mode) {
                skills.push(skill);
            }
        }
    }

    skills
}

fn load_skill_toml(path: &Path, load_mode: SkillLoadMode) -> Result<Skill> {
    let content = std::fs::read_to_string(path)?;

    match load_mode {
        SkillLoadMode::Full => {
            let manifest: SkillManifest = toml::from_str(&content)?;

            Ok(Skill {
                name: manifest.skill.name,
                description: manifest.skill.description,
                version: manifest.skill.version,
                author: manifest.skill.author,
                tags: manifest.skill.tags,
                tools: manifest.tools,
                prompts: manifest.prompts,
                location: Some(path.to_path_buf()),
            })
        }
        SkillLoadMode::MetadataOnly => {
            let manifest: SkillMetadataManifest = toml::from_str(&content)?;

            Ok(Skill {
                name: manifest.skill.name,
                description: manifest.skill.description,
                version: manifest.skill.version,
                author: manifest.skill.author,
                tags: manifest.skill.tags,
                tools: Vec::new(),
                prompts: Vec::new(),
                location: Some(path.to_path_buf()),
            })
        }
    }
}

fn load_skill_md(path: &Path, dir: &Path, load_mode: SkillLoadMode) -> Result<Skill> {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("unknown").to_string();

    let (description, prompts) = match load_mode {
        SkillLoadMode::Full => {
            let content = std::fs::read_to_string(path)?;
            (extract_description(&content), vec![content])
        }
        SkillLoadMode::MetadataOnly => (extract_description_from_markdown(path)?, Vec::new()),
    };

    Ok(Skill {
        name,
        description,
        version: "0.1.0".to_string(),
        author: None,
        tags: Vec::new(),
        tools: Vec::new(),
        prompts,
        location: Some(path.to_path_buf()),
    })
}

fn extract_description(content: &str) -> String {
    content
        .lines()
        .find(|line| !line.starts_with('#') && !line.trim().is_empty())
        .unwrap_or("No description")
        .trim()
        .to_string()
}

fn extract_description_from_markdown(path: &Path) -> Result<String> {
    let file = std::fs::File::open(path)?;
    let reader = std::io::BufReader::new(file);

    for line in reader.lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        return Ok(trimmed.to_string());
    }

    Ok("No description".to_string())
}
#[cfg(test)]
#[path = "loader_tests.rs"]
mod loader_tests;

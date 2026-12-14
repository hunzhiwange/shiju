use crate::types::{
    Skill, SkillLoadMode, SkillManifest, SkillMetadataManifest,
};
use anyhow::Result;
use serde::Deserialize;
use std::path::Path;
use config_skills::SkillSecurityConfig;

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum StringOrStrings {
    One(String),
    Many(Vec<String>),
}

impl StringOrStrings {
    fn into_vec(self) -> Vec<String> {
        match self {
            Self::One(value) => sanitize_frontmatter_value(Some(&value)).into_iter().collect(),
            Self::Many(values) => values
                .into_iter()
                .filter_map(|value| sanitize_frontmatter_value(Some(&value)))
                .collect(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct MarkdownSkillFrontmatter {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    when_to_use: Option<String>,
    #[serde(default, rename = "allowed-tools")]
    allowed_tools: Option<StringOrStrings>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default, rename = "disable-model-invocation")]
    disable_model_invocation: bool,
    #[serde(default = "default_user_invocable", rename = "user-invocable")]
    user_invocable: bool,
    #[serde(default)]
    hooks: Option<serde_yaml::Value>,
    #[serde(default)]
    context: Option<String>,
    #[serde(default)]
    paths: Option<StringOrStrings>,
    #[serde(default)]
    effort: Option<String>,
    #[serde(default, rename = "argument-hint")]
    argument_hint: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct MarkdownSkillMetadata {
    pub display_name: Option<String>,
    pub description: Option<String>,
}

fn default_user_invocable() -> bool {
    true
}

pub fn read_markdown_skill_metadata(path: &Path) -> Result<MarkdownSkillMetadata> {
    let content = std::fs::read_to_string(path)?;
    Ok(parse_markdown_skill_metadata(&content))
}

pub fn parse_markdown_skill_metadata(content: &str) -> MarkdownSkillMetadata {
    let frontmatter = parse_markdown_skill_frontmatter(content);
    let display_name =
        frontmatter.as_ref().and_then(|meta| sanitize_frontmatter_value(meta.name.as_deref()));
    let description = frontmatter
        .as_ref()
        .and_then(|meta| sanitize_frontmatter_value(meta.description.as_deref()))
        .or_else(|| extract_description_from_body(markdown_body(content)));

    MarkdownSkillMetadata { display_name, description }
}

fn parse_markdown_skill_frontmatter(content: &str) -> Option<MarkdownSkillFrontmatter> {
    let mut lines = content.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }

    let mut yaml = String::new();
    for line in lines {
        if line.trim() == "---" {
            return serde_yaml::from_str(&yaml).ok();
        }
        yaml.push_str(line);
        yaml.push('\n');
    }

    None
}

fn sanitize_frontmatter_value(value: Option<&str>) -> Option<String> {
    value.map(str::trim).filter(|value| !value.is_empty()).map(ToString::to_string)
}

fn markdown_body(content: &str) -> &str {
    let mut parts = content.split_inclusive('\n');
    let Some(first) = parts.next() else {
        return content;
    };
    if first.trim() != "---" {
        return content;
    }

    let mut consumed = first.len();
    for part in parts {
        consumed += part.len();
        if part.trim() == "---" {
            return &content[consumed..];
        }
    }

    content
}

fn extract_description_from_body(content: &str) -> Option<String> {
    content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#') && *line != "---")
        .map(ToString::to_string)
}

pub fn load_skills_from_directory(
    skills_dir: &Path,
    load_mode: SkillLoadMode,
    security: &SkillSecurityConfig,
) -> Vec<Skill> {
    if !skills_dir.exists() {
        return Vec::new();
    }

    crate::discovery::discover_skill_directories(skills_dir)
        .into_iter()
        .filter_map(|path| match load_skill_directory(&path, load_mode, security, false) {
            Ok(skill) => skill,
            Err(error) => {
                tracing::warn!("skipping skill directory {}: {error:#}", path.display());
                None
            }
        })
        .collect()
}

pub fn load_skill_directory(
    path: &Path,
    load_mode: SkillLoadMode,
    security: &SkillSecurityConfig,
    markdown_only: bool,
) -> Result<Option<Skill>> {
    if crate::local::is_local_skill_disabled(path) {
        return Ok(None);
    }
    let report =
        crate::audit::audit_skill_directory_with_security(path, security)?;
    anyhow::ensure!(report.is_clean(), "insecure skill directory: {}", report.summary());
    let manifest_path = path.join("SKILL.toml");
    let md_path = path.join("SKILL.md");
    if !markdown_only && manifest_path.exists() {
        load_skill_toml(&manifest_path, load_mode).map(Some)
    } else if md_path.exists() {
        load_skill_md(&md_path, path, load_mode).map(Some)
    } else {
        Ok(None)
    }
}

pub(crate) fn load_skill_toml(path: &Path, load_mode: SkillLoadMode) -> Result<Skill> {
    let content = std::fs::read_to_string(path)?;

    match load_mode {
        SkillLoadMode::Full => {
            let manifest: SkillManifest = toml::from_str(&content)
                .map_err(|_| anyhow::anyhow!("invalid skill TOML manifest: {}", path.display()))?;

            Ok(Skill {
                name: manifest.skill.name,
                description: manifest.skill.description,
                version: manifest.skill.version,
                author: manifest.skill.author,
                tags: manifest.skill.tags,
                tools: manifest.tools,
                prompts: manifest.prompts,
                location: Some(path.to_path_buf()),
                ..Skill::default()
            })
        }
        SkillLoadMode::MetadataOnly => {
            let manifest: SkillMetadataManifest = toml::from_str(&content)
                .map_err(|_| anyhow::anyhow!("invalid skill TOML manifest: {}", path.display()))?;

            Ok(Skill {
                name: manifest.skill.name,
                description: manifest.skill.description,
                version: manifest.skill.version,
                author: manifest.skill.author,
                tags: manifest.skill.tags,
                tools: Vec::new(),
                prompts: Vec::new(),
                location: Some(path.to_path_buf()),
                ..Skill::default()
            })
        }
    }
}

fn load_skill_md(path: &Path, dir: &Path, load_mode: SkillLoadMode) -> Result<Skill> {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("unknown").to_string();
    let content = std::fs::read_to_string(path)?;
    let frontmatter = parse_markdown_skill_frontmatter(&content);
    let metadata = parse_markdown_skill_metadata(&content);
    let description = metadata.description.unwrap_or_else(|| "No description".to_string());
    let prompts = match load_mode {
        SkillLoadMode::Full => vec![content],
        SkillLoadMode::MetadataOnly => Vec::new(),
    };

    Ok(Skill {
        name,
        description,
        short_description: None,
        plugin_source: None,
        agent_metadata: None,
        version: "0.1.0".to_string(),
        author: None,
        tags: Vec::new(),
        tools: Vec::new(),
        prompts,
        location: Some(path.to_path_buf()),
        when_to_use: frontmatter_string(
            frontmatter.as_ref().and_then(|meta| meta.when_to_use.as_deref()),
        ),
        allowed_tools: frontmatter
            .as_ref()
            .and_then(|meta| meta.allowed_tools.as_ref())
            .cloned()
            .map(StringOrStrings::into_vec)
            .unwrap_or_default(),
        model: frontmatter_string(frontmatter.as_ref().and_then(|meta| meta.model.as_deref())),
        disable_model_invocation: frontmatter
            .as_ref()
            .is_some_and(|meta| meta.disable_model_invocation),
        user_invocable: frontmatter
            .as_ref()
            .map(|meta| meta.user_invocable)
            .unwrap_or_else(default_user_invocable),
        hooks: frontmatter
            .as_ref()
            .and_then(|meta| meta.hooks.as_ref())
            .and_then(|hooks| serde_json::to_value(hooks).ok()),
        context: frontmatter_string(frontmatter.as_ref().and_then(|meta| meta.context.as_deref())),
        paths: frontmatter
            .as_ref()
            .and_then(|meta| meta.paths.as_ref())
            .cloned()
            .map(StringOrStrings::into_vec)
            .unwrap_or_default(),
        effort: frontmatter_string(frontmatter.as_ref().and_then(|meta| meta.effort.as_deref())),
        argument_hint: frontmatter_string(
            frontmatter.as_ref().and_then(|meta| meta.argument_hint.as_deref()),
        ),
    })
}

fn frontmatter_string(value: Option<&str>) -> Option<String> {
    sanitize_frontmatter_value(value)
}

#[cfg(test)]
fn extract_description(content: &str) -> String {
    parse_markdown_skill_metadata(content)
        .description
        .unwrap_or_else(|| "No description".to_string())
}

#[cfg(test)]
fn extract_description_from_markdown(path: &Path) -> Result<String> {
    Ok(read_markdown_skill_metadata(path)?
        .description
        .unwrap_or_else(|| "No description".to_string()))
}
#[cfg(test)]
#[path = "loader_tests.rs"]
mod loader_tests;

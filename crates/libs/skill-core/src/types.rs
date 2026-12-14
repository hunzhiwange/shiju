use crate::constants::{
    default_policy_version, default_preloaded_skill_aliases, default_version,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillDownloadPolicy {
    #[serde(default = "default_policy_version")]
    pub version: u32,

    #[serde(default = "default_preloaded_skill_aliases")]
    pub aliases: BTreeMap<String, String>,

    #[serde(default)]
    pub trusted_domains: Vec<String>,

    #[serde(default)]
    pub blocked_domains: Vec<String>,
}

impl Default for SkillDownloadPolicy {
    fn default() -> Self {
        Self {
            version: default_policy_version(),
            aliases: default_preloaded_skill_aliases(),
            trusted_domains: Vec::new(),
            blocked_domains: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SkillsShSource {
    pub(crate) owner: String,

    pub(crate) repo: String,

    pub(crate) skill: String,
}

impl SkillsShSource {
    pub(crate) fn github_repo_url(&self) -> String {
        format!("https://github.com/{}/{}.git", self.owner, self.repo)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    pub name: String,

    pub description: String,

    pub version: String,

    #[serde(default)]
    pub author: Option<String>,

    #[serde(default)]
    pub tags: Vec<String>,

    #[serde(default)]
    pub tools: Vec<SkillTool>,

    #[serde(default)]
    pub prompts: Vec<String>,

    #[serde(skip)]
    pub location: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillTool {
    pub name: String,

    pub description: String,

    pub kind: String,

    pub command: String,

    #[serde(default)]
    pub args: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SkillManifest {
    pub(crate) skill: SkillMeta,

    #[serde(default)]
    pub(crate) tools: Vec<SkillTool>,

    #[serde(default)]
    pub(crate) prompts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SkillMetadataManifest {
    pub(crate) skill: SkillMeta,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SkillMeta {
    pub(crate) name: String,

    pub(crate) description: String,

    #[serde(default = "default_version")]
    pub(crate) version: String,

    #[serde(default)]
    pub(crate) author: Option<String>,

    #[serde(default)]
    pub(crate) tags: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillsPromptInjectionMode {
    Full,

    Compact,
}

#[derive(Debug, Clone)]
pub struct SkillsConfig {
    pub prompt_injection_mode: SkillsPromptInjectionMode,
}

impl Default for SkillsConfig {
    fn default() -> Self {
        Self { prompt_injection_mode: SkillsPromptInjectionMode::Full }
    }
}

#[derive(Debug, Clone)]
pub struct SkillRuntimeConfig {
    pub workspace_dir: PathBuf,

    pub skills: SkillsConfig,
}

impl Default for SkillRuntimeConfig {
    fn default() -> Self {
        Self { workspace_dir: PathBuf::from("."), skills: SkillsConfig::default() }
    }
}

pub use agent_cli_types::SkillCommands;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SkillLoadMode {
    Full,

    MetadataOnly,
}

impl SkillLoadMode {
    pub(crate) fn from_prompt_mode(mode: SkillsPromptInjectionMode) -> Self {
        match mode {
            SkillsPromptInjectionMode::Full => Self::Full,
            SkillsPromptInjectionMode::Compact => Self::MetadataOnly,
        }
    }
}
#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;

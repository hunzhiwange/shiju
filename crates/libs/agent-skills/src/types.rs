use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::path::PathBuf;

const DEFAULT_PRELOADED_SKILL_SOURCES: [(&str, &str); 3] = [
    ("create-task-plans", "bundled:create-task-plans"),
    ("do-task-plans", "bundled:do-task-plans"),
    ("rustcodegraph", "bundled:rustcodegraph"),
];

pub fn default_preloaded_skill_aliases() -> BTreeMap<String, String> {
    DEFAULT_PRELOADED_SKILL_SOURCES
        .iter()
        .map(|(alias, source)| ((*alias).to_string(), (*source).to_string()))
        .collect()
}

pub fn default_policy_version() -> u32 {
    1
}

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    pub name: String,

    pub description: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short_description: Option<String>,

    #[serde(skip)]
    pub plugin_source: Option<PluginSkillSource>,

    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub agent_metadata: Option<super::SkillAgentMetadata>,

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

    #[serde(default)]
    pub when_to_use: Option<String>,

    #[serde(default)]
    pub allowed_tools: Vec<String>,

    #[serde(default)]
    pub model: Option<String>,

    #[serde(default)]
    pub disable_model_invocation: bool,

    #[serde(default = "default_user_invocable")]
    pub user_invocable: bool,

    #[serde(default)]
    pub hooks: Option<serde_json::Value>,

    #[serde(default)]
    pub context: Option<String>,

    #[serde(default)]
    pub paths: Vec<String>,

    #[serde(default)]
    pub effort: Option<String>,

    #[serde(default)]
    pub argument_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginSkillSource {
    pub plugin_id: String,
    pub namespace: String,
    pub root: PathBuf,
    pub relative_skill_path: PathBuf,
}

impl Skill {
    pub fn invocation_name(&self) -> String {
        match &self.plugin_source {
            Some(source) => format!("{}:{}", source.plugin_id, self.name),
            None => self.name.clone(),
        }
    }

    pub fn invocation_aliases(&self) -> Vec<String> {
        let mut names = vec![self.invocation_name()];
        let alias = match &self.plugin_source {
            Some(source) => Some(format!("{}:{}", source.namespace, self.name)),
            None => self.file_id(),
        };
        if let Some(alias) = alias
            && !names.iter().any(|name| name.eq_ignore_ascii_case(&alias))
        {
            names.push(alias);
        }
        names
    }

    pub fn file_id(&self) -> Option<String> {
        if self.plugin_source.is_some() {
            return None;
        }
        let location = self.location.as_ref()?;
        let name = location.file_name()?.to_str()?;
        if name.eq_ignore_ascii_case("SKILL.md") || name.eq_ignore_ascii_case("SKILL.toml") {
            location.parent()?.file_name()?.to_str().map(ToOwned::to_owned)
        } else {
            location.file_stem()?.to_str().map(ToOwned::to_owned)
        }
    }
}


impl Skill {
    pub fn applies_to_path(&self, path: &Path) -> bool {
        self.paths.is_empty()
            || self.paths.iter().any(|pattern| {
                glob::Pattern::new(pattern).is_ok_and(|pattern| pattern.matches_path(path))
            })
    }
}

impl Default for Skill {
    fn default() -> Self {
        Self {
            name: String::new(),
            description: String::new(),
            short_description: None,
            plugin_source: None,
            agent_metadata: None,
            version: default_version(),
            author: None,
            tags: Vec::new(),
            tools: Vec::new(),
            prompts: Vec::new(),
            location: None,
            when_to_use: None,
            allowed_tools: Vec::new(),
            model: None,
            disable_model_invocation: false,
            user_invocable: default_user_invocable(),
            hooks: None,
            context: None,
            paths: Vec::new(),
            effort: None,
            argument_hint: None,
        }
    }
}

fn default_user_invocable() -> bool {
    true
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
pub struct SkillManifest {
    pub skill: SkillMeta,

    #[serde(default)]
    pub tools: Vec<SkillTool>,

    #[serde(default)]
    pub prompts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillMetadataManifest {
    pub skill: SkillMeta,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillMeta {
    pub name: String,

    pub description: String,

    #[serde(default = "default_version")]
    pub version: String,

    #[serde(default)]
    pub author: Option<String>,

    #[serde(default)]
    pub tags: Vec<String>,
}

pub fn default_version() -> String {
    "0.1.0".to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillLoadMode {
    Full,

    MetadataOnly,
}

impl SkillLoadMode {
    pub fn from_prompt_mode(
        mode: config_skills::SkillsPromptInjectionMode,
    ) -> Self {
        match mode {
            config_skills::SkillsPromptInjectionMode::Full => Self::Full,
            config_skills::SkillsPromptInjectionMode::Compact => Self::MetadataOnly,
        }
    }
}
#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;

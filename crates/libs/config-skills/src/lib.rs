use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const PROJECT_SKILLS_DIR: &str = ".shiju-harness/skills";

pub const PROJECT_SKILL_SOURCE_PATHS: [&str; 3] = [PROJECT_SKILLS_DIR, "skills", ".agents/skills"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkillsPromptInjectionMode {
    #[default]
    Compact,
    Full,
}

pub fn parse_skills_prompt_injection_mode(raw: &str) -> Option<SkillsPromptInjectionMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "full" => Some(SkillsPromptInjectionMode::Full),
        "compact" => Some(SkillsPromptInjectionMode::Compact),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct SkillSecurityConfig {
    pub require_manifest: bool,

    pub reject_symlinks: bool,

    pub reject_script_files: bool,

    pub reject_oversized_text_files: bool,

    pub detect_high_risk_content: bool,

    pub detect_shell_chaining: bool,

    pub validate_manifest: bool,

    pub validate_markdown_links: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SkillsConfig {
    #[serde(default = "default_auto_load_project_skills")]
    pub auto_load_project_skills: bool,

    #[serde(default)]
    pub prompt_injection_mode: SkillsPromptInjectionMode,

    #[serde(default)]
    pub security: SkillSecurityConfig,
}

fn default_auto_load_project_skills() -> bool {
    true
}

impl Default for SkillsConfig {
    fn default() -> Self {
        Self {
            auto_load_project_skills: default_auto_load_project_skills(),
            prompt_injection_mode: SkillsPromptInjectionMode::default(),
            security: SkillSecurityConfig::default(),
        }
    }
}
#[cfg(test)]
#[path = "skills_tests.rs"]
mod skills_tests;

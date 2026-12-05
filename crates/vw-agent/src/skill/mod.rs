//! 技能领域的兼容入口，组合当前项目技能缓存。
//!
//! 外部来源仍须经过域名信任策略、安全审计和运行时权限限制。

pub use skill_core::audit as audit;

#[cfg(any(test, target_arch = "wasm32"))]
use skill_core::discovery as discovery;

mod skill;

#[cfg(any(test, target_arch = "wasm32"))]
use skill_core::constants as constants;

use skill_core::install as install;

use skill_core::loader as loader;

#[cfg(any(test, target_arch = "wasm32"))]
use skill_core::policy as policy;

use skill_core::prompt as prompt;

use skill_core::types as types;

pub use install::{handle_command, init_skills_dir};

pub use loader::{load_skills, load_skills_with_config};

pub use prompt::{skills_dir, skills_to_prompt, skills_to_prompt_with_mode};

pub use skill::*;

pub use types::{
    Skill, SkillCommands, SkillRuntimeConfig, SkillTool, SkillsConfig, SkillsPromptInjectionMode,
};

#[cfg(test)]
pub(crate) use policy::{host_matches_trusted_domain, resolve_skill_source_alias};
#[cfg(test)]
pub(crate) use types::SkillDownloadPolicy;

pub use skill_core::audit;

#[cfg(any(test, target_arch = "wasm32"))]
use skill_core::discovery;

mod skill;

#[cfg(any(test, target_arch = "wasm32"))]
use skill_core::constants;

use skill_core::install;

use skill_core::loader;

#[cfg(any(test, target_arch = "wasm32"))]
use skill_core::policy;

use skill_core::prompt;

use skill_core::types;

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

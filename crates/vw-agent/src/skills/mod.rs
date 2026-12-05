//! 本地与当前租户插件技能的宿主组合及兼容入口。

use std::path::Path;

mod agent_metadata;
mod audit;
mod cli;
mod discovery;
mod init;
mod installer;
mod invoked;
mod listing;
mod loader;
pub(crate) mod marketplace;
mod policy;
mod prompt;
pub mod session_mounts;
mod session_state;
pub(crate) mod shiju;
mod source;
mod types;

pub use agent_metadata::{
    SkillAgentDependency, SkillAgentInterface, SkillAgentMetadata, SkillAgentPolicy,
};
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use audit::audit_open_skill_markdown_with_security;
#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(crate) use invoked::InvokedSkillRecord;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use invoked::{InvokedSkillRecord, InvokedSkillReplay};
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use loader::{load_skill_directory, read_markdown_skill_metadata};
pub use prompt::{skills_to_prompt, skills_to_prompt_with_mode};
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use session_state::SkillListingSessionState;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use types::SkillLoadMode;
pub use types::{PluginSkillSource, Skill, SkillTool};

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use agent_skills::local::{is_local_skill_disabled, local_skill_disabled_marker_path};
#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(crate) use agent_skills::local_sources::discover_local_skill_source_dirs;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use agent_skills::local_sources::{
    LocalSkillSourceKind, discover_local_skill_source_dirs, workspace_skills_dir,
};

pub use agent_skills::catalog::{load_skills, skills_dir};

/// Compose local and active-tenant plugin inventories using runtime configuration.
pub fn load_skills_with_config(
    workspace: &Path,
    config: &crate::app::agent::config::Config,
) -> Vec<Skill> {
    agent_skills::catalog::load_skills_with_config(
        workspace,
        &config.skills,
        false,
        |mode| crate::plugins::load_plugin_skills(workspace, config, mode),
    )
}

pub(crate) fn load_skills_full_with_config(
    workspace: &Path,
    config: &crate::app::agent::config::Config,
) -> Vec<Skill> {
    agent_skills::catalog::load_skills_with_config(
        workspace,
        &config.skills,
        true,
        |mode| crate::plugins::load_plugin_skills(workspace, config, mode),
    )
}

pub(crate) fn load_project_skills_with_config(
    workspace: &Path,
    config: &crate::app::agent::config::Config,
) -> Vec<Skill> {
    agent_skills::catalog::load_project_skills_with_config(workspace, &config.skills)
}

/// 初始化工作空间技能目录；已存在时不重复创建，目录或文件写入失败时返回错误。
///
/// # 示例
///
/// ```rust,no_run
/// use std::path::Path;
/// use vibewindow::app::agent::skills::init_skills_dir;
///
/// let workspace = Path::new("/path/to/workspace");
/// init_skills_dir(workspace).expect("初始化技能目录失败");
/// ```
pub fn init_skills_dir(workspace_dir: &Path) -> anyhow::Result<()> {
    init::init_skills_dir(workspace_dir)
}

/// 执行技能管理命令，使用当前配置中的宿主技能库存。
///
/// # 示例
///
/// ```rust,no_run
/// use vibewindow::app::agent::skill::SkillCommands;
/// use vibewindow::app::agent::config::Config;
/// use vibewindow::app::agent::skills::handle_command;
/// use std::path::Path;
///
/// let workspace = Path::new("/path/to/workspace");
/// let config = Config::load(workspace).unwrap();
/// let command = SkillCommands::List;
/// handle_command(command, &config).expect("命令执行失败");
/// ```
pub fn handle_command(
    command: crate::app::agent::skill::SkillCommands,
    config: &crate::app::agent::config::Config,
) -> anyhow::Result<()> {
    cli::handle_command(command, config)
}

/// Load the same inbound session sources for catalog refresh and native invocation.
pub(crate) fn load_session_skills(
    workspace: &Path,
    config: &crate::config::Config,
    sources: &crate::acp::mounts::SessionSkillSources,
    full: bool,
) -> anyhow::Result<Vec<Skill>> {
    agent_skills::catalog::load_session_skills(
        workspace,
        &config.skills,
        sources,
        full,
        |mode| crate::plugins::load_plugin_skills(workspace, config, mode),
    )
}

#[cfg(test)]
mod mod_tests;

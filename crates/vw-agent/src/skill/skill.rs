//! 当前项目技能缓存与目录组装。
use crate::app::agent::project::instance;
#[cfg(not(target_arch = "wasm32"))]
use crate::app::agent::{config, flag};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
pub use skill_core::project::{Info, State};

/// 首次访问时加载技能状态，并按项目实例缓存。
fn instance_state()
-> impl Fn() -> crate::app::agent::project::BoxFuture<Arc<State>> + Send + Sync + 'static {
    instance::state(
        "skill",
        || async { load_state().await },
        None::<fn(Arc<State>) -> crate::app::agent::project::BoxFuture<()>>,
    )
}

/// 按 SKILL.md frontmatter 的名称查询当前项目缓存中的技能。
pub async fn get(name: &str) -> Option<Info> {
    instance_state()().await.skills.get(name).cloned()
}

/// 返回当前项目缓存中的全部技能，避免重新扫描文件系统。
pub async fn all() -> Vec<Info> {
    instance_state()().await.skills.values().cloned().collect()
}

/// 返回当前已加载技能的来源目录。
pub async fn dirs() -> Vec<String> {
    instance_state()().await.dirs.clone()
}

#[cfg(target_arch = "wasm32")]
async fn load_state() -> State {
    State::default()
}

#[cfg(not(target_arch = "wasm32"))]
async fn load_state() -> State {
    let mut external_dirs = Vec::new();
    if !*flag::VIBEWINDOW_DISABLE_EXTERNAL_SKILLS {
        let start = instance::directory();
        let workspace_dir = if start.is_empty() { None } else { Some(PathBuf::from(&start)) };
        external_dirs = crate::app::agent::skills::discover_local_skill_source_dirs(
            workspace_dir.as_deref(),
        ).into_iter().map(|source| source.path).collect();
    }
    skill_core::project::load_state(&external_dirs, || config::directories()).await
}
#[cfg(test)]
#[path = "skill_tests.rs"]
mod skill_tests;

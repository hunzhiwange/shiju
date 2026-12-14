use runtime_flags as flag;
use agent_paths as global;
use agent_project::instance;
use agent_util::filesystem;
use std::path::{Path, PathBuf};
pub use session_instructions::instruction_discovery::*;
pub fn system_sources() -> Vec<Source> {
    let managed_config = flag::vibewindow_config_dir().map(PathBuf::from);
    let current_directory = (!flag::vibewindow_disable_project_config())
        .then(|| filesystem::normalize_path(instance::directory()));
    let worktree = (!flag::vibewindow_disable_project_config()).then(|| {
        let worktree = instance::worktree();
        if worktree.is_empty() { None } else { Some(filesystem::normalize_path(worktree)) }
    });

    discover(&DiscoveryRoots {
        managed_config,
        user_config: Some(global::paths().config.clone()),
        current_directory,
        worktree: worktree.flatten(),
        project_config_enabled: !flag::vibewindow_disable_project_config(),
    })
}

pub fn workspace_sources(workspace: &Path) -> Vec<Source> {
    let workspace = filesystem::normalize_path(workspace);
    discover(&DiscoveryRoots {
        managed_config: flag::vibewindow_config_dir().map(PathBuf::from),
        user_config: Some(global::paths().config.clone()),
        current_directory: Some(workspace.clone()),
        worktree: Some(workspace),
        project_config_enabled: !flag::vibewindow_disable_project_config(),
    })
}

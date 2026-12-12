use std::path::{Path, PathBuf};

#[cfg(windows)]
pub mod windows_private_dir;

pub const CONFIG_JSON_FILENAME: &str = "shiju.json";

pub const PROD_HOME_CONFIG_DIR_NAME: &str = ".shiju-harness";
pub const DEV_HOME_CONFIG_DIR_NAME: &str = ".shiju-harness-dev";
pub const PROD_APP_DIR_NAME: &str = "shiju";
pub const DEV_APP_DIR_NAME: &str = "shiju-dev";
pub const TASK_WORKTREES_DIR_NAME: &str = "task-worktrees";

pub const BUNDLED_COMPUTER_USE_APP_NAME: &str = "ShiJu Computer Use.app";
pub const BUNDLED_COMPUTER_USE_EXECUTABLE: &str = "Contents/MacOS/shiju-computer-use";
pub const INSTALL_COMPUTER_USE_ARG: &str = "--install-computer-use";

pub fn bundled_computer_use_app(executable: &Path) -> Option<PathBuf> {
    let macos = executable.parent()?;
    if !macos.ends_with("Contents/MacOS") {
        return None;
    }
    Some(macos.parent()?.join("Helpers").join(BUNDLED_COMPUTER_USE_APP_NAME))
}

#[cfg(debug_assertions)]
pub const HOME_CONFIG_DIR_NAME: &str = DEV_HOME_CONFIG_DIR_NAME;
#[cfg(not(debug_assertions))]
pub const HOME_CONFIG_DIR_NAME: &str = PROD_HOME_CONFIG_DIR_NAME;

#[cfg(debug_assertions)]
pub const APP_DIR_NAME: &str = DEV_APP_DIR_NAME;
#[cfg(not(debug_assertions))]
pub const APP_DIR_NAME: &str = PROD_APP_DIR_NAME;

pub fn home_config_dir(home: impl AsRef<Path>) -> PathBuf {
    home.as_ref().join(HOME_CONFIG_DIR_NAME)
}

pub const BUILTIN_WORKSPACE_PROJECT_NAME: &str = "workspace";

pub fn builtin_workspace_project_dir(home: impl AsRef<Path>) -> PathBuf {
    home_config_dir(home).join("workspace").join("project")
}

pub fn global_database_path(home: impl AsRef<Path>) -> PathBuf {
    home_config_dir(home).join("database").join("vibe-window.sqlite3")
}

pub fn global_database_config_path(home: impl AsRef<Path>) -> PathBuf {
    home_config_dir(home).join("database").join("config.json")
}

pub fn task_worktrees_dir(home: impl AsRef<Path>) -> PathBuf {
    home_config_dir(home).join(TASK_WORKTREES_DIR_NAME)
}

pub fn task_plan_storage_dir(home: impl AsRef<Path>) -> PathBuf {
    home_config_dir(home).join("storage").join("plan")
}

pub fn root_config_dir() -> PathBuf {
    PathBuf::from("/").join(HOME_CONFIG_DIR_NAME)
}

pub fn tilde_config_path(relative: &str) -> String {
    let relative = relative.trim_start_matches('/');
    if relative.is_empty() {
        format!("~/{HOME_CONFIG_DIR_NAME}")
    } else {
        format!("~/{HOME_CONFIG_DIR_NAME}/{relative}")
    }
}

#[cfg(test)]
#[path = "paths_tests.rs"]
mod paths_tests;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RecentProjectMeta {
    pub path: String,
    pub name: String,
    #[serde(default)]
    pub task_board_settings: Option<desktop_task_model::models::TaskBoardSettings>,
    #[serde(default = "default_recent_project_session_auto_refresh")]
    pub session_auto_refresh: bool,
    #[serde(default = "default_recent_project_session_refresh_interval_seconds")]
    pub session_refresh_interval_seconds: u64,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub icon_color: Option<String>,
    #[serde(default)]
    pub worktree_start_command: Option<String>,
}

pub const fn default_recent_project_session_auto_refresh() -> bool {
    true
}

pub const fn default_recent_project_session_refresh_interval_seconds() -> u64 {
    60
}

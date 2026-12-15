use crate::project_message::edit_meta::RecentProjectMeta;
use iced::Point;
use std::collections::{HashMap, HashSet};

pub struct State<Message> {
    pub project_is_git_repo: bool,
    pub project_id: Option<String>,
    pub project_updated_at_ms: Option<u64>,
    pub recent_projects: Vec<String>,
    pub file_index_cache: HashMap<String, Vec<String>>,
    pub file_index_revision: u64,
    pub next_tree_refresh: u64,
    pub tree_refreshes: HashMap<String, (u64, iced::task::Handle)>,
    pub file_tree_model_cache: HashMap<String, desktop_file_tree::model::FileTreeNode>,
    pub search_panel_file_cache_query: String,
    pub search_panel_file_cache_project_path: Option<String>,
    pub search_panel_file_cache_revision: u64,
    pub search_panel_file_cache_results: Vec<String>,
    pub project_sessions: HashMap<String, Vec<session_info::Info>>,
    pub project_session_load_counts: HashMap<String, usize>,
    pub session_tree_expanded: HashSet<String>,
    pub project_sessions_loading: HashSet<String>,
    pub project_session_has_vertical_scrollbar: HashMap<String, bool>,
    pub session_menu_id: Option<String>,
    pub session_menu_anchor: Option<Point>,
    pub project_tools_menu_path: Option<String>,
    pub new_session_picker_project: Option<String>,
    pub new_session_creating: bool,
    pub new_session_picker_options: Vec<(String, String)>,
    pub project_worktree_enabled: HashMap<String, bool>,
    pub project_worktree_save_queue: std::collections::VecDeque<iced::Task<Message>>,
    pub project_worktree_save_running: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub project_worktree_save_idle: Option<tokio::sync::watch::Sender<bool>>,
    pub new_session_last_directory: Option<String>,
    pub new_session_worktree_name: String,
    pub new_session_confirm_delete_directory: Option<String>,
    pub new_session_force_delete_directory: Option<String>,
    pub new_session_delete_error: Option<String>,
    pub new_session_confirm_reset_directory: Option<String>,
    pub new_session_reset_error: Option<String>,
    pub recent_projects_edits: Vec<String>,
    pub recent_project_delete_confirm_idx: Option<usize>,
    pub recent_project_query: String,
    pub recent_project_remove_confirm_path: Option<String>,
    pub recent_projects_meta: Vec<RecentProjectMeta>,
    pub file_tree_expanded: Vec<String>,
    pub file_tree_expanded_set: HashSet<String>,
    pub hovered_recent_project: Option<String>,
}
impl<Message> State<Message> {
    pub fn new(
        cfg: &serde_json::Value,
        recent_projects: Vec<String>,
        recent_meta: Vec<RecentProjectMeta>,
        cfg_project_worktree_enabled: HashMap<String, bool>,
    ) -> Self {
        let recent_projects_edits = {
            let recent = &recent_projects;
            recent.iter().map(|p| crate::basic::display_name_for_path(&recent_meta, p)).collect()
        };
        let cfg_new_session_last_directory = cfg
            .get("new_session_last_directory")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let cfg_file_tree_expanded = cfg
            .get("file_tree_expanded")
            .and_then(serde_json::Value::as_array)
            .map(|paths| {
                paths
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        Self {
            project_is_git_repo: false,
            project_id: None,
            project_updated_at_ms: None,
            recent_projects,
            file_index_cache: HashMap::new(),
            file_index_revision: 0,
            next_tree_refresh: 0,
            tree_refreshes: HashMap::new(),
            file_tree_model_cache: HashMap::new(),
            search_panel_file_cache_query: String::new(),
            search_panel_file_cache_project_path: None,
            search_panel_file_cache_revision: 0,
            search_panel_file_cache_results: Vec::new(),
            project_sessions: std::collections::HashMap::new(),
            project_session_load_counts: std::collections::HashMap::new(),
            session_tree_expanded: std::collections::HashSet::new(),
            project_sessions_loading: std::collections::HashSet::new(),
            project_session_has_vertical_scrollbar: std::collections::HashMap::new(),
            session_menu_id: None,
            session_menu_anchor: None,
            project_tools_menu_path: None,
            new_session_picker_project: None,
            new_session_creating: false,
            new_session_picker_options: Vec::new(),
            project_worktree_enabled: cfg_project_worktree_enabled,
            project_worktree_save_queue: Default::default(),
            project_worktree_save_running: false,
            #[cfg(not(target_arch = "wasm32"))]
            project_worktree_save_idle: None,
            new_session_last_directory: cfg_new_session_last_directory,
            new_session_worktree_name: String::new(),
            new_session_confirm_delete_directory: None,
            new_session_force_delete_directory: None,
            new_session_delete_error: None,
            new_session_confirm_reset_directory: None,
            new_session_reset_error: None,
            recent_projects_edits,
            recent_project_delete_confirm_idx: None,
            recent_project_query: String::new(),
            recent_project_remove_confirm_path: None,
            recent_projects_meta: recent_meta,
            file_tree_expanded: cfg_file_tree_expanded.clone(),
            file_tree_expanded_set: cfg_file_tree_expanded.into_iter().collect(),
            hovered_recent_project: None,
        }
    }
}

impl<Message> State<Message> {
    pub fn apply_preferences(&mut self, cfg: &serde_json::Value) {
        if let Some(paths) = cfg.get("file_tree_expanded").and_then(serde_json::Value::as_array) {
            self.file_tree_expanded =
                paths.iter().filter_map(|value| value.as_str().map(str::to_owned)).collect();
            self.file_tree_expanded_set = self.file_tree_expanded.iter().cloned().collect();
        }
        if let Some(value) = cfg.get("new_session_last_directory") {
            self.new_session_last_directory = value.as_str().map(str::to_owned);
        }
    }
}

impl<Message> State<Message> {
    pub fn current_file_index(&self, project: Option<&str>) -> &[String] {
        project.and_then(|path| self.file_index_cache.get(path).map(Vec::as_slice)).unwrap_or(&[])
    }
    pub fn refresh_search_panel(&mut self, project: Option<&str>, query: String) {
        let Some(results) = crate::basic::refresh_search_panel_file_results(
            self.current_file_index(project),
            &query,
            project,
            self.file_index_revision,
            &self.search_panel_file_cache_query,
            self.search_panel_file_cache_project_path.as_deref(),
            self.search_panel_file_cache_revision,
        ) else {
            return;
        };
        self.search_panel_file_cache_query = query;
        self.search_panel_file_cache_project_path = project.map(str::to_owned);
        self.search_panel_file_cache_revision = self.file_index_revision;
        self.search_panel_file_cache_results = results;
    }
    pub fn set_file_index(&mut self, path: &str, files: Vec<String>) {
        let tree = desktop_file_tree::model::build_file_tree_model(path, &files);
        self.set_file_tree(path, files, tree);
    }
    pub fn set_file_tree(
        &mut self,
        path: &str,
        files: Vec<String>,
        tree: desktop_file_tree::model::FileTreeNode,
    ) {
        self.file_index_cache.insert(path.to_owned(), files);
        self.file_tree_model_cache.insert(path.to_owned(), tree);
        self.file_index_revision = self.file_index_revision.wrapping_add(1);
    }
}

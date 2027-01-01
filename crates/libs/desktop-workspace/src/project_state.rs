use crate::project_message::edit_meta::RecentProjectMeta;
use iced::Point;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

pub const PROJECT_FILE_CACHE_MAX_PROJECTS: usize = 8;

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
    file_cache_lru: VecDeque<String>,
    pub file_tree_visible_cache: desktop_file_tree::model::VisibleTreeCache,
    pub file_tree_expanded_revision: u64,
    pub file_tree_viewport_project: Option<String>,
    pub file_tree_viewport: desktop_file_tree::model::FileTreeViewport,
    pub search_panel_projects_revision: u64,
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
            file_cache_lru: VecDeque::new(),
            file_tree_visible_cache: desktop_file_tree::model::VisibleTreeCache::default(),
            file_tree_expanded_revision: 0,
            file_tree_viewport_project: None,
            file_tree_viewport: desktop_file_tree::model::FileTreeViewport::default(),
            search_panel_projects_revision: 0,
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
            self.file_tree_expanded_revision = self.file_tree_expanded_revision.wrapping_add(1);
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

    pub fn touch_project_file_cache(&mut self, path: &str) {
        if !self.file_index_cache.contains_key(path)
            && !self.file_tree_model_cache.contains_key(path)
        {
            return;
        }
        self.file_cache_lru.retain(|entry| entry != path);
        self.file_cache_lru.push_back(path.to_owned());
    }

    pub fn prune_project_file_caches(
        &mut self,
        max_projects: usize,
        protected: Option<&str>,
    ) -> Vec<String> {
        self.file_cache_lru.retain(|path| {
            self.file_index_cache.contains_key(path)
                || self.file_tree_model_cache.contains_key(path)
        });

        let mut untracked: Vec<String> = self
            .file_index_cache
            .keys()
            .chain(self.file_tree_model_cache.keys())
            .filter(|path| !self.file_cache_lru.iter().any(|entry| entry == *path))
            .cloned()
            .collect();
        untracked.sort();
        untracked.dedup();
        for path in untracked.into_iter().rev() {
            self.file_cache_lru.push_front(path);
        }

        let mut evicted = Vec::new();
        while self.file_index_cache.len() > max_projects
            || self.file_tree_model_cache.len() > max_projects
        {
            let Some(pos) =
                self.file_cache_lru.iter().position(|path| protected != Some(path.as_str()))
            else {
                break;
            };
            let Some(oldest) = self.file_cache_lru.remove(pos) else {
                break;
            };
            let removed_index = self.file_index_cache.remove(&oldest).is_some();
            let removed_tree = self.file_tree_model_cache.remove(&oldest).is_some();
            if removed_index || removed_tree {
                evicted.push(oldest);
            }
        }
        evicted
    }

    pub fn refresh_search_panel(&mut self, project: Option<&str>, query: String) {
        if let Some(path) = project {
            self.touch_project_file_cache(path);
        }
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
        self.touch_project_file_cache(path);
        let _ = self.prune_project_file_caches(PROJECT_FILE_CACHE_MAX_PROJECTS, Some(path));
        self.file_tree_visible_cache.invalidate();
        self.file_index_revision = self.file_index_revision.wrapping_add(1);
    }

    pub fn bump_file_tree_expanded_revision(&mut self) {
        self.file_tree_expanded_revision = self.file_tree_expanded_revision.wrapping_add(1);
    }

    pub fn bump_search_panel_projects_revision(&mut self) {
        self.search_panel_projects_revision = self.search_panel_projects_revision.wrapping_add(1);
    }

    pub fn set_file_tree_scroll(&mut self, scroll_offset_y: f32, viewport_height: f32) {
        self.file_tree_viewport.scroll_offset_y = scroll_offset_y.max(0.0);
        if viewport_height > 0.0 {
            self.file_tree_viewport.viewport_height = viewport_height;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn visible_file_tree_rows(
        &mut self,
        project_root: &str,
        filter: &str,
        root_collapsed: bool,
        git_changed_files: &[String],
        git_changes_revision: u64,
        create_parent: Option<&str>,
        rename_path: Option<&str>,
    ) -> Arc<desktop_file_tree::model::VisibleTreeList> {
        let key = desktop_file_tree::model::VisibleTreeCacheKey {
            project_root: project_root.to_owned(),
            tree_revision: self.file_index_revision,
            expanded_revision: self.file_tree_expanded_revision,
            filter_query: filter.to_owned(),
            root_collapsed,
            git_changes_revision,
            create_parent: create_parent.map(str::to_owned),
            rename_path: rename_path.map(str::to_owned),
        };
        let tree_model = self.file_tree_model_cache.get(project_root);
        let file_index = self.file_index_cache.get(project_root).map(Vec::as_slice).unwrap_or(&[]);
        let expanded = &self.file_tree_expanded_set;
        self.file_tree_visible_cache.get_or_build(key, || {
            let fallback;
            let tree = match tree_model.filter(|tree| tree.has_entries()) {
                Some(tree) => tree,
                None => {
                    fallback =
                        desktop_file_tree::model::build_file_tree_model(project_root, file_index);
                    &fallback
                }
            };
            let changed = desktop_file_tree::tree_list::changed_tree_paths_set(git_changed_files);
            desktop_file_tree::model::flatten_file_tree(
                project_root,
                tree,
                expanded,
                root_collapsed,
                filter,
                &changed,
                create_parent,
                rename_path,
            )
        })
    }
}

#[cfg(test)]
#[path = "project_state_tests.rs"]
mod tests;

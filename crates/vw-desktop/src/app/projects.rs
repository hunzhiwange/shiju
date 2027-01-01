use super::RecentProjectMeta;
use super::project_dirs;
use super::{Screen, message};
use crate::app::Message;
use crate::app::App;
use iced::Task;

pub use desktop_workspace::projects::ProjectBranchSnapshot;
pub fn save_recent_projects_meta_background(v: Vec<RecentProjectMeta>) { desktop_workspace::projects::save_recent_projects_meta_background(project_dirs(), v) }
pub fn load_recent_projects() -> Vec<String> {
    desktop_workspace::projects::load_recent_projects(project_dirs())
}
pub fn save_recent_projects(recent: &Vec<String>) { desktop_workspace::projects::save_recent_projects(project_dirs(), recent) }
pub fn push_recent_project(recent: &mut Vec<String>, path: String) { desktop_workspace::projects::push_recent_project(project_dirs(), recent, path) }
pub fn load_recent_projects_meta() -> Vec<RecentProjectMeta> { desktop_workspace::projects::load_recent_projects_meta(project_dirs()) }
pub fn save_recent_projects_meta(v: &Vec<RecentProjectMeta>) { desktop_workspace::projects::save_recent_projects_meta(project_dirs(), v) }
#[allow(dead_code)]
fn load_project_branches(path: String) -> ProjectBranchSnapshot {
    let selected_branch = super::components::git_panel::current_branch(&path);
    let branches = super::components::git_panel::list_branches(&path).unwrap_or_default();
    ProjectBranchSnapshot { project_path: path, selected_branch, branches }
}

pub(crate) fn project_settings_refresh_task(project_path: String) -> Task<Message> {
    Task::batch(vec![
        Task::done(Message::Settings(Box::new(message::settings::SettingsMessage::Agents(
            message::settings::AgentsMessage::ProjectChanged(project_path),
        )))),
        Task::done(Message::Settings(Box::new(message::settings::SettingsMessage::SkillsRefresh))),
    ])
}

impl App {
    pub(crate) fn terminal_project_path(&self) -> Option<&str> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(path) = &self.terminal_project_override {
                return Some(path);
            }
        }
        self.navigation_tabs.project_path.as_deref()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn select_terminal_project(&mut self, path: String) -> bool {
        if self.terminal_project_path() == Some(path.as_str()) {
            return false;
        }

        let previous = self.terminal_project_path().map(str::to_owned);
        self.replace_project_terminal(previous, Some(path.clone()));
        self.terminal_project_override =
            (self.navigation_tabs.project_path.as_ref() != Some(&path)).then_some(path);
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn has_linked_terminal_project(&self) -> bool {
        self.terminal_project_override.as_deref().is_some_and(|directory| {
            self.workbench_projects.linked_directory() == Some(directory)
        })
    }

    pub fn switch_project_terminal(
        &mut self,
        previous_project_path: Option<String>,
        new_project_path: Option<String>,
    ) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.has_linked_terminal_project() {
            return false;
        }

        #[cfg(not(target_arch = "wasm32"))]
        if new_project_path.is_none() {
            if self.terminal_project_override.is_none() {
                self.terminal_project_override = previous_project_path;
            }
            return false;
        }

        #[cfg(not(target_arch = "wasm32"))]
        let previous_project_path = {
            let changed = previous_project_path != new_project_path;
            if changed && let Some(path) = new_project_path.as_deref() {
                crate::app::message::terminal::workspace::remember_project(path);
            }
            if changed || self.navigation_tabs.screen == Screen::Project {
                self.terminal_project_override.take().or(previous_project_path)
            } else {
                previous_project_path
            }
        };
        self.replace_project_terminal(previous_project_path, new_project_path)
    }

    pub(super) fn replace_project_terminal(
        &mut self,
        previous_project_path: Option<String>,
        new_project_path: Option<String>,
    ) -> bool {
        if previous_project_path == new_project_path {
            return false;
        }

        self.terminal.set_resource_group(None);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(group) = self.terminal.dock_group.take() {
            self.terminal.select_group(group);
        }

        let terminal_shell = self.terminal.shell;
        let terminal_theme = self.terminal.theme;
        let terminal_font_family = self.terminal.font_family.clone();
        let terminal_font_size = self.terminal.font_size;
        let terminal_height = self.terminal.height;

        #[cfg(not(target_arch = "wasm32"))]
        {
            use crate::app::message::terminal::workspace;
            if let Some(path) = previous_project_path.as_deref() {
                workspace::save(path, &mut self.terminal);
            }
        }
        self.terminal.finish_pointer_resize();

        if let Some(prev_path) = previous_project_path {
            let placeholder = crate::app::TerminalState::blank_with_settings(
                false,
                terminal_shell,
                terminal_theme,
                terminal_font_family.clone(),
                terminal_font_size,
                terminal_height,
            );
            let prev_terminal = std::mem::replace(&mut self.terminal, placeholder);
            self.terminals_by_project.insert(prev_path, prev_terminal);
        }

        let created = if let Some(path) = new_project_path {
            if let Some(mut state) = self.terminals_by_project.remove(&path) {
                state.reap_inactive();
                let old = std::mem::replace(&mut self.terminal, state);
                self.terminal.shell = terminal_shell;
                self.terminal.absorb_replaced(old);
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.terminal.panes.instance = iced::widget::Id::unique();
                }
                #[cfg(not(target_arch = "wasm32"))]
                if self.terminal.is_visible && super::config::gateway_client_endpoint().is_loopback() {
                    let _ = self
                        .terminal
                        .ensure_default_terminal(Some(std::path::PathBuf::from(&path)));
                }
                #[cfg(not(target_arch = "wasm32"))]
                self.terminal.apply_app_theme(&self.appearance.app_theme);
                false
            } else {
                let mut created = crate::app::TerminalState::blank_with_settings(
                    false,
                    terminal_shell,
                    terminal_theme,
                    terminal_font_family,
                    terminal_font_size,
                    terminal_height,
                );
                #[cfg(not(target_arch = "wasm32"))]
                let restored = crate::app::message::terminal::workspace::restore(&path, &mut created);
                #[cfg(target_arch = "wasm32")]
                let restored = false;
                if created.is_visible {
                    let _ = created.ensure_default_terminal(Some(std::path::PathBuf::from(&path)));
                }
                let old = std::mem::replace(&mut self.terminal, created);
                self.terminal.absorb_replaced(old);
                #[cfg(not(target_arch = "wasm32"))]
                self.terminal.apply_app_theme(&self.appearance.app_theme);
                !restored
            }
        } else {
            let blank = crate::app::TerminalState::blank_with_settings(
                false,
                terminal_shell,
                terminal_theme,
                terminal_font_family,
                terminal_font_size,
                terminal_height,
            );
            let old = std::mem::replace(&mut self.terminal, blank);
            self.terminal.absorb_replaced(old);
            false
        };
        if !self.terminal.is_visible && self.focus_area == super::FocusArea::Terminal {
            self.focus_area = super::FocusArea::None;
        }
        created
    }

    pub(crate) fn reset_task_board_project_state(&mut self) {
        crate::app::resource_tabs::board::runtime::leave(self);
        self.task_board.work_log = None;
        self.task_board.clear_work_project_snapshots();
        self.task_board.work_snapshot_project_id = None;
        #[cfg(not(target_arch = "wasm32"))]
        self.task_quick_actions.board.close();
        self.workspace_state.project_is_git_repo = false;
        self.task_board.task_board_loading = false;
        self.task_board.work_sidebar_opening_task = None;
        self.task_board.work_search = None;
        self.task_board.work_toolbar_menu = None;
        self.task_board.work_sidebar_menu = None;
        self.task_board.task_board_workflow_generation =
            crate::app::message::task_board::next_agent_scheduler_status_generation();
        self.task_board.task_labels.clear();
        self.task_board.task_releases.clear();
        self.task_board.task_modules.clear();
        self.task_board.task_properties.clear();
        self.task_board.task_properties_generation = self.task_board.task_board_workflow_generation;
        self.task_board.task_property_save_in_progress = None;
        self.task_board.task_board_draft.property_changes.clear();
        self.task_board.task_labels_generation = self.task_board.task_board_workflow_generation;
        self.task_board.task_releases_generation = self.task_board.task_board_workflow_generation;
        self.task_board.task_modules_generation = self.task_board.task_board_workflow_generation;
        self.task_board.task_label_save_in_progress = None;
        self.task_board.task_release_save_in_progress = None;
        self.task_board.task_module_save_in_progress = None;
        self.task_board.task_board_draft.label_ids = None;
        self.task_board.task_board_draft.affected_version_ids = None;
        self.task_board.task_board_draft.release_ids = None;
        self.task_board.task_board_draft.module_ids = None;
        self.task_board.task_board_tasks.clear();
        self.task_board.task_parent_ids.clear();
        self.task_board.task_subtask_phases.clear();
        self.task_board.blocked_subtask_phases.clear();
        self.task_board.blocked_task_dependencies.clear();
        self.task_board.task_board_tasks_pending_persistence.clear();
        self.task_board.task_board_selected_tasks.clear();
        self.task_board.task_table_hovered_row = None;
        self.task_board.task_board_bulk_active_status = None;
        self.task_board.bulk_catalog_open = None;
        self.task_board.bulk_catalog_query.clear();
        self.task_board.bulk_catalog_pending = None;
        self.task_board.list_bulk_pending = None;
        self.task_board.close_list_bulk_picker();
        self.task_board.task_board_manual_merge_queue.clear();
        self.task_board.task_board_selected_task = None;
        self.task_board.task_board_viewing_logs = None;
        self.task_board.work_detail_inline = false;
        self.task_board.work_detail_automatic = false;
        self.task_board.task_board_detail_tab = Default::default();
        self.task_board.task_board_log_cache.clear();
        self.task_board.task_board_editing_task_id = None;
        self.task_board.task_board_dragging = None;
        self.task_board.task_board_drag_pending = None;
        self.task_board.task_board_executor = crate::app::task::TaskExecutorState::new();
        self.task_board.task_board_next_scheduler_tick_at_ms = 0;
        self.task_board.task_board_next_auto_promote_tick_at_ms = 0;
        self.task_board.task_board_next_auto_merge_tick_at_ms = 0;
        self.task_board.task_board_worktree_desired_capacity = None;
        self.task_board.task_board_last_log_flush_at_ms = 0;
        self.task_board.task_board_log_scan_cursor = 0;
        self.task_board.task_board_timeout_scan_cursor = 0;
        self.task_board.task_board_schedule_scan_cursor = 0;
        self.task_board.task_board_worktree_maintenance_in_flight = false;
        self.task_board.task_board_worktree_snapshot_loading = false;
        self.task_board.task_board_worktree_slot_recycle_in_flight = false;
        self.task_board.task_board_worktree_snapshot = None;
        self.task_board.task_board_last_worktree_snapshot_at_ms = 0;
        self.task_board.task_board_context_menu = None;
        self.task_board.task_board_logs_editor = iced::widget::text_editor::Content::new();
        self.task_board.task_board_logs_auto_scroll = true;
        self.task_board.task_board_logs_context_menu_open = false;
        self.task_board.task_board_logs_context_menu_pos = None;
        self.task_board.task_board_logs_scroll_top_line = 0.0;
        self.task_board.task_board_logs_scroll_remainder = 0.0;
        self.task_board.task_board_logs_viewport_height = 0.0;
        self.task_board.task_board_create_submit_success = false;
        self.task_board.task_board_edit_submit_success = false;
        self.task_board.task_board_is_import_mode = false;
        self.task_board.import = Default::default();
        self.task_board.task_board_import_editor = iced::widget::text_editor::Content::new();
        self.task_board.task_board_column_has_vertical_scrollbar.clear();
    }

    pub fn open_project_and_index(&mut self, path: String) -> Task<Message> {
        let open = self.open_project(path);
        Task::batch([open, self.refresh_project_files_and_git()])
    }

    pub(crate) fn reset_project_file_panel(&mut self) {
        self.file_manager.file_filter.clear();
        self.file_manager.file_manager_changes_refreshing = false;
        self.file_manager.file_manager_file_tree_refreshing = false;
        self.git.git_focused_file = None;
        self.git.git_diff_file_metas.clear();
        self.git.git_diff_file_metas_loading = false;
        self.git.git_diff_file_metas_repo_path = None;
        self.git.git_diff_contents.clear();
        self.git.git_diff_contents_loading.clear();
    }

    pub(crate) fn refresh_project_files_and_git(&mut self) -> Task<Message> {
        self.git.git_changed_files.clear();
        self.git.git_changed_files_loading = false;
        self.git.git_changed_files_repo_path = None;
        self.git.git_worktree_options.clear();
        self.git.selected_git_worktree_directory = None;
        self.git.git_worktree_options_loading = false;
        self.git.git_worktree_options_project_path = None;
        self.git.git_worktree_menu_open = false;

        #[cfg(target_arch = "wasm32")]
        {
            message::project::refresh_file_index(self)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(path) = self.navigation_tabs.project_path.as_ref() else {
                return Task::none();
            };
            let index = if self.has_file_index(path) {
                message::project::helpers::refresh_file_index(self)
            } else {
                // FileIndexLoaded displays the disk cache and requests a fresh snapshot.
                let path = path.clone();
                let path_clone = path.clone();
                Task::perform(
                    async move {
                        message::spawn_blocking_opt(move || Some(super::load_file_index(&path_clone)))
                            .await
                            .unwrap_or_default()
                    },
                    move |result| {
                        Message::Project(Box::new(message::ProjectMessage::FileIndexLoaded {
                            project_path: path,
                            result,
                        }))
                    },
                )
            };
            Task::batch([
                index,
                Task::done(Message::Git(Box::new(message::GitMessage::RefreshGitPanelData))),
            ])
        }
    }

    pub fn open_first_recent_project_or_home(&mut self) -> Task<Message> {
        if let Some(path) = self.workspace_state.recent_projects.first().cloned() {
            self.open_project_and_index(path)
        } else {
            Task::done(Message::View(Box::new(message::ViewMessage::GoHome)))
        }
    }

    pub fn switch_work_space_preserving_chat(&mut self, path: String) -> Task<Message> {
        if self.navigation_tabs.project_path.as_deref() == Some(path.as_str()) {
            return Task::none();
        }

        self.cache_active_session_chat();
        let carried_chat = self.chat_view.chat.clone();
        let carried_usage = self.chat_view.usage.clone();
        let carried_view_state = self.chat_view.active_session_view_state.clone();
        let mut carried_runtime = self.current_session_runtime();

        let task = if crate::app::resource_tabs::chat::change_project(self, &path) {
            self.session_state.session_view_cache.navigation_generation += 1;
            let previous = self.navigation_tabs.project_path.clone();
            self.navigation_tabs.switch_preview_project(Some(path.clone()));
            desktop_session::message::chat::lifecycle::initialize_draft(
                &mut carried_runtime, path.clone(), carried_chat.len(),
            );
            let open = self.start_project(path, previous, None);
            Task::batch([open, self.refresh_project_files_and_git()])
        } else {
            self.open_project_and_index(path)
        };

        carried_runtime.draft_publication_pending = false;
        carried_runtime.draft_request_failed = false;
        carried_runtime.fork_execution_started = None;
        carried_runtime.fork_request_submitted = false;
        carried_runtime.fork_agent_selected = false;
        carried_runtime.request_lifecycle.is_requesting = false;
        carried_runtime.request_lifecycle.request_started_ms = 0;
        carried_runtime.request_lifecycle.submit_anim = 0;
        carried_runtime.has_unseen_success = false;
        carried_runtime.request_lifecycle.active_agent_request = None;
        carried_runtime.request_lifecycle.queue.clear();
        carried_runtime.restore_model_from_history = false;
        self.session_state.active_session_id = None;
        *self.current_session_runtime_mut() = carried_runtime;
        self.chat_view.chat = carried_chat;
        self.chat_view.chat_message_ids = vec![None; self.chat_view.chat.len()];
        self.chat_view.usage = carried_usage;
        self.chat_view.active_session_view_state = carried_view_state;
        self.chat_view.active_session_view_state.updated_ms = 0;
        self.invalidate_chat_ui_state();

        task
    }

    pub fn open_project(&mut self, path: String) -> Task<Message> {
        crate::app::resource_tabs::board::runtime::leave(self);
        crate::app::resource_tabs::chat::leave(self);
        self.session_state.session_view_cache.navigation_generation += 1;
        let previous_project_path = self.navigation_tabs.begin_project(&path);
        self.start_project(path, previous_project_path, None)
    }

    pub(crate) fn start_restored_project(
        &mut self,
        path: String,
        previous_project_path: Option<String>,
    ) -> Task<Message> {
        let restore = self.session_state.parked_project_tab_sessions.contains_key(&path)
            .then_some(self.session_state.session_view_cache.navigation_generation);
        let open = self.start_project(path, previous_project_path, restore);
        Task::batch([open, self.refresh_project_files_and_git()])
    }

    fn start_project(
        &mut self,
        path: String,
        previous_project_path: Option<String>,
        restore: Option<u64>,
    ) -> Task<Message> {
        let project_changed = previous_project_path.as_deref() != Some(path.as_str());
        if project_changed {
            self.reset_project_file_panel();
            self.navigation_mode.work_current_project_menu = None;
            self.workspace_state.project_is_git_repo = false;
            self.reset_task_board_project_state();
        }

        self.task_board.task_board_settings = desktop_workspace::projects::project_board_settings(&self.workspace_state.recent_projects_meta, &path);

        #[cfg(not(target_arch = "wasm32"))]
        if !self.preview_state.lsp_disabled
            && let Some(active_preview_path) = self.navigation_tabs.active_preview_path.clone()
        {
            let _ =
                crate::app::message::preview::lsp::sync_lsp_for_path(self, &active_preview_path);
        }

        self.navigation_tabs.screen = Screen::Project;
        self.switch_project_terminal(previous_project_path, self.navigation_tabs.project_path.clone());
        let reap_task = crate::app::message::terminal::reap_retired_task(self);
        self.session_state.agent_stream_id = self.session_state.agent_stream_id.wrapping_add(1);
        if project_changed {
            self.workspace_state.project_id = None;
        }
        let reload_task = if restore.is_some() {
            self.reload_sessions_for_tab(Some(path.clone()), restore)
        } else {
            self.reload_sessions_for_project(Some(path.clone()))
        };

        self.clear_expanded_files();
        self.refresh_search_panel_file_cache();
        self.refresh_file_search_cache();

        self.refresh_branches();

        let deferred_path = path.clone();
        let deferred_task =
            Task::done(Message::Project(Box::new(message::ProjectMessage::StartDeferredTasks {
                project_path: deferred_path,
            })));
        let settings_refresh_task = project_settings_refresh_task(path);
        let preferences_task = self.reload_project_chat_preferences(project_changed);
        Task::batch(vec![
            reap_task,
            reload_task,
            deferred_task,
            preferences_task,
            settings_refresh_task,
            #[cfg(not(target_arch = "wasm32"))]
            crate::app::workbench_projects::ensure_project_catalog(self),
        ])
    }

    pub fn refresh_branches(&mut self) {
        desktop_workspace::projects::refresh_branches(self.navigation_tabs.project_path.as_deref(),
            &mut self.git.selected_branch, &mut self.git.branches, &mut self.workspace_state.project_updated_at_ms);
    }
}

#[cfg(test)]
#[path = "projects_tests.rs"]
mod projects_tests;

//! # 项目管理模块
//!
//! 本模块提供项目持久化与运行时管理的核心能力，包括：
//! - 最近项目列表与元数据的加载、保存、迁移与解析
//! - 项目切换时终端、会话、预览、标签页等运行时状态的隔离与恢复
//! - 打开项目时的标签页创建、配置加载、Git分支刷新与文件索引异步启动
//!
//! 主要公开函数：
//! - [`load_recent_projects`]: 读取待迁移的旧版项目路径
//! - [`load_recent_projects_meta`]/[`save_recent_projects_meta`]: 最近项目元数据的读写
//!
//! 主要 App 方法：
//! - [`App::open_project`]: 打开指定路径的项目，完成状态切换、配置加载、会话重载、信息拉取
//! - [`App::open_project_and_index`]: 打开项目并在需要时启动后台文件索引
//! - [`App::switch_project_terminal`]: 切换项目对应的终端状态（按项目隔离、不存在则新建）
//! - [`App::refresh_branches`]: 基于当前项目路径刷新 Git 分支列表与当前分支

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
        Task::done(Message::Settings(message::settings::SettingsMessage::Agents(
            message::settings::AgentsMessage::ProjectChanged(project_path),
        ))),
        Task::done(Message::Settings(message::settings::SettingsMessage::SkillsRefresh)),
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

    /// 切换项目对应的终端状态
    ///
    /// 实现项目级终端隔离：每个项目维护独立的终端会话。
    /// 切换时保存旧项目的终端状态到内存映射，并恢复或创建新项目的终端。
    ///
    /// # 参数
    ///
    /// - `previous_project_path` - 前一个项目的路径（如果有），其终端状态会被保存
    /// - `new_project_path` - 新项目的路径（如果有），会恢复或创建对应的终端状态
    ///
    /// # 返回值
    ///
    /// - `true` - 新项目没有缓存的终端状态，创建了全新终端（通常需要初始化）
    /// - `false` - 已恢复内存或磁盘状态，或无需切换
    ///
    /// # 行为说明
    ///
    /// - 进入聊天页时，终端沿用已联动的项目，或恢复当前聊天项目的状态
    /// - 离开项目页时，停靠面板保留当前终端项目
    /// - 保存旧终端时会保留当前可见性、Shell、主题、字体等设置
    /// - 新项目若已有缓存状态则直接恢复；否则创建以该项目目录为工作目录的新终端
    /// - `wasm32` 目标会跳过主题应用以避免平台差异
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

        // 保存当前终端的运行时配置，用于创建占位符或新建终端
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

        // 如果存在前一个项目，保存其终端状态到映射表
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

        // 处理新项目路径
        let created = if let Some(path) = new_project_path {
            // 尝试恢复已有终端状态
            if let Some(state) = self.terminals_by_project.remove(&path) {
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
                // 没有缓存状态：先占位，仅在面板可见时懒创建 PTY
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
            // 没有新项目路径，创建空白终端（保持设置）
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
        self.task_board.task_board_column_has_vertical_scrollbar.clear();
    }

    /// 打开项目并在需要时启动后台文件索引
    ///
    /// 组合了项目打开与文件索引的异步任务：
    /// - 如果项目已有文件索引缓存，仅刷新 Git 变更文件
    /// - 如果没有索引缓存，会启动后台任务扫描并索引项目文件
    ///
    /// # 参数
    ///
    /// - `path` - 要打开的项目绝对路径
    ///
    /// # 返回值
    ///
    /// - `Task<Message>` - 包含以下任务的批处理任务：
    ///   - 打开项目的任务（来自 [`App::open_project`]）
    ///   - 文件索引任务（仅当需要时）
    ///   - Git 变更文件刷新任务
    pub fn open_project_and_index(&mut self, path: String) -> Task<Message> {
        let open_task = self.open_project(path.clone());
        self.index_open_project(path, open_task)
    }

    fn index_open_project(&mut self, path: String, open_task: Task<Message>) -> Task<Message> {
        #[cfg(target_arch = "wasm32")]
        {
            let index_task = message::project::refresh_file_index(self);
            return Task::batch(vec![open_task, index_task]);
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            // 检查是否已有索引缓存
            if self.has_file_index(&path) {
                let mut tasks = vec![
                    open_task,
                    Task::done(Message::Git(message::GitMessage::RefreshGitPanelData)),
                ];
                let needs_refresh =
                    self.workspace_state.file_index_cache.get(&path).is_some_and(|files| files.is_empty());
                if needs_refresh {
                    tasks.push(message::project::helpers::refresh_file_index(self));
                }
                return Task::batch(tasks);
            }

            // 启动后台索引任务
            let path_clone = path.clone();
            let index_task = Task::perform(
                async move {
                    message::spawn_blocking_opt(move || Some(super::load_file_index(&path_clone)))
                        .await
                        .unwrap_or_default()
                },
                move |result| {
                    Message::Project(message::ProjectMessage::FileIndexLoaded {
                        project_path: path,
                        result,
                    })
                },
            );
            Task::batch(vec![
                open_task,
                index_task,
                Task::done(Message::Git(message::GitMessage::RefreshGitPanelData)),
            ])
        }
    }

    /// 删除当前项目后打开剩余列表中的第一个项目；没有项目时返回首页。
    pub fn open_first_recent_project_or_home(&mut self) -> Task<Message> {
        if let Some(path) = self.workspace_state.recent_projects.first().cloned() {
            self.open_project_and_index(path)
        } else {
            Task::done(Message::View(message::ViewMessage::GoHome))
        }
    }

    /// 切换工作模式空间，并把当前聊天作为新空间中的未提交会话继续保留。
    pub fn switch_work_space_preserving_chat(&mut self, path: String) -> Task<Message> {
        if self.navigation_tabs.project_path.as_deref() == Some(path.as_str()) {
            return Task::none();
        }

        self.cache_active_session_chat();
        let carried_chat = self.chat_view.chat.clone();
        let carried_usage = self.chat_view.usage.clone();
        let carried_view_state = self.chat_view.active_session_view_state.clone();
        let mut carried_runtime = self.current_session_runtime();

        let task = self.open_project_and_index(path);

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

    /// 打开指定路径的项目
    ///
    /// 执行完整的项目切换流程：
    /// - 管理标签页（关闭 Apps 中间页、创建/切换项目标签页）
    /// - 保存并恢复预览标签页状态
    /// - 加载项目特定的任务看板设置与聊天偏好
    /// - 切换终端状态（按项目隔离）
    /// - 重置项目 ID、重载会话、加载项目信息
    /// - 刷新 Git 分支列表、清空展开的文件节点
    /// - 加载网关项目详情
    ///
    /// # 参数
    ///
    /// - `path` - 要打开的项目绝对路径
    ///
    /// # 返回值
    ///
    /// - `Task<Message>` - 包含会话重载与项目信息加载的批处理任务
    pub fn open_project(&mut self, path: String) -> Task<Message> {
        self.session_state.session_view_cache.navigation_generation += 1;
        let (previous_project_path, added) = self.navigation_tabs.begin_project(&path);
        let open = self.start_project(path, previous_project_path);
        if added {
            Task::batch([open, self.save_open_project_tabs()])
        } else {
            open
        }
    }

    pub(crate) fn save_open_project_tabs(&mut self) -> Task<Message> {
        let paths = self.navigation_tabs.open_project_paths().collect::<Vec<_>>();
        self.save_desktop_preference(
            gateway_desktop_settings::OPEN_PROJECT_TABS_PREF_KEY,
            serde_json::json!(paths),
        )
    }

    // Tab selection has already switched previews and parked the previous session.
    pub(crate) fn start_restored_project(
        &mut self,
        path: String,
        previous_project_path: Option<String>,
    ) -> Task<Message> {
        let open = self.start_project(path.clone(), previous_project_path);
        self.index_open_project(path, open)
    }

    fn start_project(&mut self, path: String, previous_project_path: Option<String>) -> Task<Message> {
        let project_changed = previous_project_path.as_deref() != Some(path.as_str());
        if project_changed {
            self.file_manager.file_filter.clear();
            self.navigation_mode.work_current_project_menu = None;
            self.workspace_state.project_is_git_repo = false;
            self.reset_task_board_project_state();
        }

        // 加载项目特定的任务看板设置
        self.task_board.task_board_settings = desktop_workspace::projects::project_board_settings(&self.workspace_state.recent_projects_meta, &path);

        #[cfg(not(target_arch = "wasm32"))]
        if let Some(manager) = self.lsp_manager.as_mut() {
            manager.prestart_for_project(&path);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if !self.preview_state.lsp_disabled
            && let Some(active_preview_path) = self.navigation_tabs.active_preview_path.clone()
        {
            let _ =
                crate::app::message::preview::lsp::sync_lsp_for_path(self, &active_preview_path);
        }

        // 切换到该项目的终端状态
        self.navigation_tabs.screen = Screen::Project;
        self.switch_project_terminal(previous_project_path, self.navigation_tabs.project_path.clone());
        let reap_task = crate::app::message::terminal::reap_retired_task(self);
        // 使离开前尚未完成的首次发送失效；重开同一项目保留已解析的身份。
        self.session_state.agent_stream_id = self.session_state.agent_stream_id.wrapping_add(1);
        if project_changed {
            self.workspace_state.project_id = None;
        }
        let reload_task = self.reload_sessions_for_project(Some(path.clone()));

        // 重置 Git 相关状态
        self.git.git_changed_files.clear();
        self.git.git_changed_files_loading = false;
        self.git.git_changed_files_repo_path = None;
        self.git.git_worktree_options.clear();
        self.git.selected_git_worktree_directory = None;
        self.git.git_worktree_options_loading = false;
        self.git.git_worktree_options_project_path = None;
        self.git.git_worktree_menu_open = false;

        self.clear_expanded_files();
        self.refresh_search_panel_file_cache();
        self.refresh_file_search_cache();

        // 清空分支信息并异步刷新，避免切换项目时阻塞 UI
        self.refresh_branches();

        let deferred_path = path.clone();
        let deferred_task =
            Task::done(Message::Project(message::ProjectMessage::StartDeferredTasks {
                project_path: deferred_path,
            }));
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

    /// 刷新当前项目的 Git 分支信息
    ///
    /// 基于当前 `project_path` 更新：
    /// - `selected_branch`: 当前所在分支名称
    /// - `branches`: 分支列表（清空后由后续逻辑填充）
    pub fn refresh_branches(&mut self) {
        desktop_workspace::projects::refresh_branches(self.navigation_tabs.project_path.as_deref(),
            &mut self.git.selected_branch, &mut self.git.branches, &mut self.workspace_state.project_updated_at_ms);
    }
}

#[cfg(test)]
#[path = "projects_tests.rs"]
mod projects_tests;

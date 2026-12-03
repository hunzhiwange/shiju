//! Task-board state ownership and initial values, independent of the desktop App.
use crate::message::{TaskBoardDetailTab, TaskBoardSettingsModalTab};
use crate::work_views::{
    BuiltinWorkView, SavedWorkDisplay, SidebarProject, SidebarWorkView, TableGrouping, WorkDateCalendar,
    WorkDateField, WorkDateRange, WorkDisplay, WorkDisplayProfiles, WorkFilterField,
    WorkAdvancedFilterDraft, WorkFilterContext, WorkPriorityLevel, WorkScopeField, WorkScopeSelection, WorkSidebarMenu,
    WorkProjectView, WorkToolbarMenu,
};
use iced::widget::{Id, pane_grid, text_editor};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub use crate::work_views::TaskBoardViewMode;

pub enum DetailPane {
    Content,
    Properties,
}

pub enum WorkDetailedPane {
    List,
    Detail,
}

#[derive(Default)]
pub struct FormPromptState {
    pub preview: Option<desktop_editor::components::markdown_editor::PreviewDocument>,
    pub toolbar_menu: Option<crate::detail::PromptToolbarMenu>,
    pub text_color: Option<String>,
}

pub struct WorkProjectSnapshot {
    pub project_id: String,
    pub directory: String,
    pub name: Option<String>,
    pub settings: desktop_task_model::TaskBoardSettings,
    pub tasks: Vec<desktop_task_model::Task>,
    pub task_parent_ids: HashMap<String, String>,
    pub read_model: vw_api_agent_scheduler::AgentSchedulerTaskBoardSnapshotReadModelDto,
    pub read_task_ids: BTreeSet<String>,
    pub viewed_at_ms: BTreeMap<String, u64>,
    pub personal_task_ids: Vec<String>,
    pub subscribed_task_ids: BTreeSet<String>,
}

impl WorkProjectSnapshot {
    pub fn filter_context(&self, task: &desktop_task_model::Task, configured_agent: bool) -> WorkFilterContext<'_> {
        let viewer_id = self.read_model.viewer_id.as_deref();
        WorkFilterContext {
            unread: !self.read_task_ids.contains(&task.id),
            viewed_at_ms: self.viewed_at_ms.get(&task.id).copied(),
            project_id: Some(&self.project_id),
            project_progress: self.read_model.project_progress,
            viewer_id,
            configured_agent,
            subscribed: viewer_id.is_some_and(|viewer| match &task.follower_ids {
                Some(ids) => ids.iter().any(|id| id == viewer),
                None => self.subscribed_task_ids.contains(&task.id),
            }),
        }
    }
}

pub struct State {
    pub work_prefs_project: Option<String>,
    pub detail: crate::detail::State,
    pub create: crate::creation::State,
    pub detail_sidebar: crate::detail::SidebarPreferences,
    pub detail_layout: pane_grid::State<DetailPane>,
    pub work_detail_inline: bool,
    pub work_detailed_layout: pane_grid::State<WorkDetailedPane>,
    pub subtask_display: crate::detail::subtasks::DisplayPreferences,
    pub task_parent_ids: HashMap<String, String>,
    pub task_subtask_phases: HashMap<String, u16>,
    pub blocked_subtask_phases: HashMap<String, u16>,
    pub blocked_task_dependencies: HashMap<String, Vec<String>>,
    pub saved_work_views: Vec<crate::work_views::SavedWorkView>,
    pub selected_work_view: Option<String>,
    pub work_filter: crate::work_views::WorkViewFilter,
    pub work_advanced_filter: Option<WorkAdvancedFilterDraft>,
    pub work_editor_open: bool,
    pub work_view_name: String,
    pub work_view_name_editing: bool,
    pub work_task_types: Vec<desktop_task_model::TaskType>,
    pub work_task_type_excluded: bool,
    pub work_status_input: String,
    pub work_status_excluded: bool,
    pub work_filter_agent_running: Option<bool>,
    pub work_unread_only: bool,
    pub work_read_task_ids: BTreeSet<String>,
    pub work_viewed_at_ms: BTreeMap<String, u64>,
    pub work_min_input: String,
    pub work_max_input: String,
    pub work_priority_levels: Vec<WorkPriorityLevel>,
    pub work_priority_excluded: bool,
    pub work_date_field: WorkDateField,
    pub work_date_range: Option<WorkDateRange>,
    pub work_date_calendar: Option<WorkDateCalendar>,
    pub work_scope_selections: BTreeMap<WorkScopeField, WorkScopeSelection>,
    pub work_snapshot_project_id: Option<String>,
    pub work_project_snapshots: Vec<WorkProjectSnapshot>,
    pub work_projects_request: Option<u64>,
    pub work_projects_load_failed: bool,
    pub work_project_progress: Option<vw_api_agent_scheduler::AgentSchedulerProjectProgress>,
    pub work_viewer_id: Option<String>,
    pub recent_assignees: Vec<String>,
    pub work_subscriptions: BTreeMap<String, BTreeSet<String>>,
    pub work_agent_input: String,
    pub work_label_ids: Vec<String>,
    pub work_affected_version_ids: Vec<String>,
    pub work_affected_versions_excluded: bool,
    pub work_affected_version_status: vw_api_agent_scheduler::AgentSchedulerTaskReleaseStatus,
    pub work_release_ids: Vec<String>,
    pub work_releases_excluded: bool,
    pub work_release_status: vw_api_agent_scheduler::AgentSchedulerTaskReleaseStatus,
    pub work_module_ids: Vec<String>,
    pub work_labels_excluded: bool,
    pub work_modules_excluded: bool,
    pub work_property_values: vw_api_agent_scheduler::AgentSchedulerTaskPropertyValues,
    pub work_unset_properties: BTreeSet<String>,
    pub task_properties: Vec<vw_api_agent_scheduler::AgentSchedulerTaskPropertyDto>,
    pub task_properties_generation: u64,
    pub task_property_save_in_progress: Option<u64>,
    pub task_labels: Vec<vw_api_agent_scheduler::AgentSchedulerTaskLabelDto>,
    pub task_labels_generation: u64,
    pub task_label_save_in_progress: Option<u64>,
    pub task_releases: Vec<vw_api_agent_scheduler::AgentSchedulerTaskReleaseDto>,
    pub task_releases_generation: u64,
    pub task_release_save_in_progress: Option<u64>,
    pub task_modules: Vec<vw_api_agent_scheduler::AgentSchedulerTaskModuleDto>,
    pub task_modules_generation: u64,
    pub task_module_save_in_progress: Option<u64>,
    pub work_view: crate::work_views::BuiltinWorkView,
    pub work_project: Option<WorkProjectView>,
    pub work_log: Option<crate::work_log::State>,
    pub personal_tasks: HashMap<String, Vec<String>>,
    pub pinned_tasks: std::collections::BTreeSet<String>,
    /// 是否显示任务看板
    pub show_task_board: bool,
    /// 任务看板是否正在加载
    pub task_board_loading: bool,
    pub task_board_workflow_generation: u64,
    pub scheduled_tasks_refresh: Option<(String, u64)>,
    /// 任务看板当前视图模式
    pub task_board_view_mode: TaskBoardViewMode,
    pub work_display: WorkDisplayProfiles,
    builtin_work_display: Option<SavedWorkDisplay>,
    pub work_table_columns_query: Option<String>,
    pub work_toolbar_menu: Option<WorkToolbarMenu>,
    pub work_filter_field: Option<WorkFilterField>,
    pub work_filter_query: String,
    pub work_filter_value_query: String,
    pub hidden_work_sidebar_views: Vec<SidebarWorkView>,
    pub work_sidebar_visible: Option<bool>,
    pub work_sidebar_views_hovered: bool,
    pub work_sidebar_hovered_view: Option<SidebarWorkView>,
    pub work_sidebar_view_expansion: HashMap<SidebarWorkView, bool>,
    pub work_sidebar_show_counts: bool,
    pub work_sidebar_task_limits: HashMap<SidebarWorkView, usize>,
    pub work_sidebar_projects: HashMap<String, SidebarProject>,
    pub work_sidebar_opening_task: Option<(String, String)>,
    pub work_sidebar_menu: Option<WorkSidebarMenu>,
    pub work_search: Option<String>,
    pub collapsed_work_groups: HashSet<crate::work_views::WorkDisplayGroup>,
    pub task_table_hovered_row: Option<String>,
    /// 任务看板任务列表
    pub task_board_tasks: Vec<desktop_task_model::models::Task>,
    /// 本地终态正在持久化、需避免旧网关快照覆盖的任务 ID
    pub task_board_tasks_pending_persistence: HashSet<String>,

    /// 任务看板创建对话框是否打开
    pub task_board_create_modal_open: bool,
    /// 任务看板草稿
    pub task_board_draft: desktop_task_model::models::TaskDraft,
    /// 任务看板上次使用的模型
    pub task_board_last_model: String,
    /// 任务看板上次使用的 ACP 智能体
    pub task_board_last_acp_agent: Option<String>,
    /// 任务看板批量选中的任务 ID 集合
    pub task_board_selected_tasks: HashSet<String>,
    /// 当前启用批量操作的任务状态列
    pub task_board_bulk_active_status: Option<desktop_task_model::models::TaskStatus>,
    pub bulk_catalog_open: Option<crate::bulk::CatalogField>,
    pub bulk_release_status: vw_api_agent_scheduler::AgentSchedulerTaskReleaseStatus,
    pub bulk_catalog_query: String,
    pub bulk_catalog_pending: Option<u64>,
    pub list_bulk_pending: Option<u64>,
    pub list_bulk_picker: Option<crate::bulk::ListBulkPicker>,
    pub list_bulk_query: String,
    pub list_bulk_calendar_month: Option<chrono::NaiveDate>,
    pub list_bulk_property_text: iced::widget::text_editor::Content,
    pub list_bulk_property_draft: Option<Option<vw_api_agent_scheduler::AgentSchedulerTaskPropertyValue>>,
    /// 任务看板批量设置优先级输入
    pub task_board_bulk_priority_input: String,
    /// 任务看板批量设置模型输入
    pub task_board_bulk_model_input: String,
    /// 任务看板批量设置代理
    pub task_board_bulk_agent: String,
    /// 任务看板批量设置 ACP 智能体
    pub task_board_bulk_acp_agent: Option<String>,
    /// 任务看板批量设置推理强度
    pub task_board_bulk_reasoning_effort: Option<vw_api_chat_identity::ReasoningEffortDto>,
    /// 任务看板手动批量合并队列
    pub task_board_manual_merge_queue: Vec<String>,
    /// 任务看板选中的任务 ID
    pub task_board_selected_task: Option<String>,
    /// 任务看板正在查看日志的任务
    pub task_board_viewing_logs: Option<desktop_task_model::models::Task>,
    /// 任务看板详情面板当前标签页
    pub task_board_detail_tab: TaskBoardDetailTab,
    /// 任务看板按任务 ID 缓存的内存日志
    pub task_board_log_cache: HashMap<String, Vec<desktop_task_model::models::TaskLogEntry>>,
    /// 任务看板正在编辑的任务 ID
    pub task_board_editing_task_id: Option<String>,
    /// 任务看板拖动中的任务（任务 ID，状态）
    pub task_board_dragging: Option<(String, desktop_task_model::models::TaskStatus)>,
    /// 任务看板待放置的任务（任务 ID，目标状态，位置）
    pub task_board_drag_pending:
        Option<(String, desktop_task_model::models::TaskStatus, iced::Point)>,
    /// 任务看板状态过滤器
    pub task_board_filter_status: Option<desktop_task_model::models::TaskStatus>,
    /// 任务看板优先级过滤器（最小值，最大值）
    pub task_board_filter_priority: Option<(u32, u32)>,
    /// 任务看板是否按优先级排序
    pub task_board_sort_by_priority: bool,
    /// 任务看板是否升序排序
    pub task_board_sort_ascending: bool,
    /// 任务看板设置
    pub task_board_settings: desktop_task_model::models::TaskBoardSettings,
    /// 任务看板执行器状态
    pub task_board_executor: desktop_task_executor::executor::state::TaskExecutorState,
    /// 任务看板执行器是否正在运行
    pub task_board_executor_running: bool,
    /// 任务看板下次刷新时间（毫秒时间戳）
    pub task_board_next_refresh_at_ms: u64,
    /// 任务看板下次调度器触发时间（毫秒时间戳）
    pub task_board_next_scheduler_tick_at_ms: u64,
    /// 任务看板下次自动晋升触发时间（毫秒时间戳）
    pub task_board_next_auto_promote_tick_at_ms: u64,
    /// 任务看板下次自动合并触发时间（毫秒时间戳）
    pub task_board_next_auto_merge_tick_at_ms: u64,
    /// gateway 任务池调度返回的 worktree 目标容量
    pub task_board_worktree_desired_capacity: Option<u32>,
    /// 任务看板上次日志刷新时间（毫秒时间戳）
    pub task_board_last_log_flush_at_ms: u64,
    /// 任务看板日志扫描游标
    pub task_board_log_scan_cursor: usize,
    /// 任务看板超时扫描游标
    pub task_board_timeout_scan_cursor: usize,
    /// 任务看板调度扫描游标
    pub task_board_schedule_scan_cursor: usize,
    /// 任务看板执行器弹出框是否打开
    pub task_board_executor_popover: bool,
    /// 任务看板批量执行器弹出框是否打开
    pub task_board_bulk_executor_popover: bool,
    /// 任务看板批量模型弹出框是否打开
    pub task_board_bulk_model_popover: bool,
    /// 任务看板 worktree 维护是否进行中
    pub task_board_worktree_maintenance_in_flight: bool,
    /// 任务看板 worktree 快照是否正在加载
    pub task_board_worktree_snapshot_loading: bool,
    /// 任务看板单槽回收是否进行中
    pub task_board_worktree_slot_recycle_in_flight: bool,
    /// 任务看板 worktree 池快照
    pub task_board_worktree_snapshot:
        Option<desktop_task_executor::executor::state::WorktreePoolSnapshot>,
    /// 任务看板上次 worktree 快照时间（毫秒时间戳）
    pub task_board_last_worktree_snapshot_at_ms: u64,
    /// 任务看板是否显示像素办公室
    pub task_board_worktree_pixel_office: bool,
    /// 任务看板上下文菜单（任务 ID，X，Y）
    pub task_board_context_menu: Option<(String, f32, f32)>,
    /// 任务看板新建子任务内容
    /// 任务看板描述编辑器
    pub task_board_desc_editor: text_editor::Content,
    /// 任务看板提示词编辑器
    pub task_board_prompt_editor: text_editor::Content,
    pub form_prompt: FormPromptState,
    /// 任务看板日志查看器（只读，可选择复制）
    pub task_board_logs_editor: text_editor::Content,
    /// 任务看板日志编辑器 ID
    pub task_board_logs_editor_id: Id,
    /// 任务看板日志是否自动跟随到底部
    pub task_board_logs_auto_scroll: bool,
    /// 任务看板日志右键菜单是否打开
    pub task_board_logs_context_menu_open: bool,
    /// 任务看板日志右键菜单位置
    pub task_board_logs_context_menu_pos: Option<(f32, f32)>,
    /// 任务看板日志当前顶部滚动行号
    pub task_board_logs_scroll_top_line: f32,
    /// 任务看板日志滚轮累积的小数行偏移
    pub task_board_logs_scroll_remainder: f32,
    /// 任务看板日志编辑器视口高度
    pub task_board_logs_viewport_height: f32,
    /// 任务看板模型选择弹出框是否打开
    pub task_board_model_popover: bool,
    /// 任务看板创建后是否清除提示词
    pub task_board_clear_prompt_after_create: bool,
    /// 任务看板创建后是否关闭对话框
    pub task_board_close_after_create: bool,
    /// 任务看板编辑后是否关闭详情面板
    pub task_board_close_after_edit: bool,
    /// 任务看板创建是否成功
    pub task_board_create_submit_success: bool,
    /// 任务看板编辑是否成功
    pub task_board_edit_submit_success: bool,
    /// 任务看板设置对话框是否打开
    pub task_board_settings_modal_open: bool,
    /// 任务看板设置对话框当前标签页
    pub task_board_settings_modal_tab: TaskBoardSettingsModalTab,
    /// 任务看板是否为导入模式
    pub task_board_is_import_mode: bool,
    /// 任务看板导入编辑器
    pub task_board_import_editor: text_editor::Content,
    /// 任务看板导入提示词面板是否折叠
    /// 任务看板每个状态列是否显示纵向滚动条
    pub task_board_column_has_vertical_scrollbar:
        HashMap<desktop_task_model::models::TaskStatus, bool>,
}

impl State {
    pub fn new(cfg: &serde_json::Value, acp_agent: Option<String>, init_ms: u64) -> Self {
        Self {
            // ========== 任务板基础状态 ==========
            work_prefs_project: None,
            detail: Default::default(),
            detail_sidebar: Default::default(),
            detail_layout: pane_grid::State::with_configuration(pane_grid::Configuration::Split {
                axis: pane_grid::Axis::Vertical,
                ratio: 2.0 / 3.0,
                a: Box::new(pane_grid::Configuration::Pane(DetailPane::Content)),
                b: Box::new(pane_grid::Configuration::Pane(DetailPane::Properties)),
            }),
            work_detail_inline: false,
            work_detailed_layout: pane_grid::State::with_configuration(
                pane_grid::Configuration::Split {
                    axis: pane_grid::Axis::Vertical,
                    ratio: 0.20,
                    a: Box::new(pane_grid::Configuration::Pane(WorkDetailedPane::List)),
                    b: Box::new(pane_grid::Configuration::Pane(WorkDetailedPane::Detail)),
                },
            ),
            subtask_display: Default::default(),
            task_parent_ids: HashMap::new(),
            task_subtask_phases: HashMap::new(),
            blocked_subtask_phases: HashMap::new(),
            blocked_task_dependencies: HashMap::new(),
            saved_work_views: Vec::new(),
            selected_work_view: None,
            work_filter: Default::default(),
            work_advanced_filter: None,
            work_editor_open: false,
            work_view_name: String::new(),
            work_view_name_editing: false,
            work_task_types: Vec::new(),
            work_task_type_excluded: false,
            work_status_input: String::new(),
            work_status_excluded: false,
            work_filter_agent_running: None,
            work_unread_only: false,
            work_read_task_ids: BTreeSet::new(),
            work_viewed_at_ms: BTreeMap::new(),
            work_min_input: String::new(),
            work_max_input: String::new(),
            work_priority_levels: Vec::new(),
            work_priority_excluded: false,
            work_date_field: WorkDateField::default(),
            work_date_range: None,
            work_date_calendar: None,
            work_scope_selections: BTreeMap::new(),
            work_snapshot_project_id: None,
            work_project_snapshots: Vec::new(),
            work_projects_request: None,
            work_projects_load_failed: false,
            work_project_progress: None,
            work_viewer_id: None,
            recent_assignees: Vec::new(),
            work_subscriptions: BTreeMap::new(),
            work_agent_input: String::new(),
            work_label_ids: Vec::new(),
            work_affected_version_ids: Vec::new(),
            work_affected_versions_excluded: false,
            work_affected_version_status: desktop_task_model::TaskVersionField::Affected.initial_status(),
            work_release_ids: Vec::new(),
            work_releases_excluded: false,
            work_release_status: Default::default(),
            work_module_ids: Vec::new(),
            work_labels_excluded: false,
            work_modules_excluded: false,
            work_property_values: Default::default(),
            work_unset_properties: BTreeSet::new(),
            task_properties: Vec::new(),
            task_properties_generation: 0,
            task_property_save_in_progress: None,
            task_labels: Vec::new(),
            task_labels_generation: 0,
            task_label_save_in_progress: None,
            task_releases: Vec::new(),
            task_releases_generation: 0,
            task_release_save_in_progress: None,
            task_modules: Vec::new(),
            task_modules_generation: 0,
            task_module_save_in_progress: None,
            work_view: crate::work_views::BuiltinWorkView::AllTasks,
            work_project: None,
            work_log: None,
            personal_tasks: HashMap::new(),
            pinned_tasks: Default::default(),
            show_task_board: false,
            task_board_loading: false,
            task_board_workflow_generation: 0,
            scheduled_tasks_refresh: None,
            task_board_view_mode: TaskBoardViewMode::default(),
            work_display: WorkDisplayProfiles::from_shared(WorkDisplay {
                hide_empty_statuses: true,
                ..Default::default()
            }),
            builtin_work_display: None,
            work_table_columns_query: None,
            work_toolbar_menu: None,
            work_filter_field: None,
            work_filter_query: String::new(),
            work_filter_value_query: String::new(),
            hidden_work_sidebar_views: Vec::new(),
            work_sidebar_visible: None,
            work_sidebar_views_hovered: false,
            work_sidebar_hovered_view: None,
            work_sidebar_view_expansion: HashMap::new(),
            work_sidebar_show_counts: true,
            work_sidebar_task_limits: HashMap::new(),
            work_sidebar_projects: HashMap::new(),
            work_sidebar_opening_task: None,
            work_sidebar_menu: None,
            work_search: None,
            collapsed_work_groups: HashSet::new(),
            task_table_hovered_row: None,
            task_board_tasks: Vec::new(),
            task_board_tasks_pending_persistence: std::collections::HashSet::new(),
            task_board_create_modal_open: false,
            task_board_settings_modal_open: false,
            task_board_settings_modal_tab: TaskBoardSettingsModalTab::default(),

            // ========== 任务导入 ==========
            task_board_is_import_mode: false,
            task_board_import_editor: iced::widget::text_editor::Content::new(),
            task_board_column_has_vertical_scrollbar: std::collections::HashMap::new(),

            // ========== 任务草稿和执行 ==========
            task_board_draft: desktop_task_model::models::TaskDraft::default(),
            create: crate::creation::State::default(),
            task_board_last_model: "auto".to_string(),
            task_board_last_acp_agent: acp_agent.clone(),
            task_board_selected_tasks: std::collections::HashSet::new(),
            task_board_bulk_active_status: None,
            bulk_catalog_open: None,
            bulk_release_status: Default::default(),
            bulk_catalog_query: String::new(),
            bulk_catalog_pending: None,
            list_bulk_pending: None,
            list_bulk_picker: None,
            list_bulk_query: String::new(),
            list_bulk_calendar_month: None,
            list_bulk_property_text: iced::widget::text_editor::Content::new(),
            list_bulk_property_draft: None,
            task_board_bulk_priority_input: "999".to_string(),
            task_board_bulk_model_input: "auto".to_string(),
            task_board_bulk_agent: desktop_task_model::models::TASK_AGENT_MAIN.to_string(),
            task_board_bulk_acp_agent: acp_agent.clone(),
            task_board_bulk_reasoning_effort: None,
            task_board_manual_merge_queue: Vec::new(),
            task_board_selected_task: None,
            task_board_viewing_logs: None,
            task_board_detail_tab: TaskBoardDetailTab::default(),
            task_board_log_cache: std::collections::HashMap::new(),
            task_board_editing_task_id: None,

            // ========== 任务拖拽和排序 ==========
            task_board_dragging: None,
            task_board_drag_pending: None,
            task_board_filter_status: None,
            task_board_filter_priority: None,
            task_board_sort_by_priority: true,
            task_board_sort_ascending: false,

            // ========== 任务板设置 ==========
            task_board_settings: desktop_task_model::models::TaskBoardSettings::new(),

            // ========== 任务执行器 ==========
            task_board_executor: desktop_task_executor::executor::state::TaskExecutorState::new(),
            task_board_executor_running: false,

            // ========== 任务板定时器 ==========
            // 下次刷新时间（60秒后）
            task_board_next_refresh_at_ms: init_ms.saturating_add(60_000),
            // 下次调度器tick（1秒后）
            task_board_next_scheduler_tick_at_ms: init_ms.saturating_add(1_000),
            // 下次自动提升tick（30秒后）
            task_board_next_auto_promote_tick_at_ms: init_ms.saturating_add(30_000),
            // 下次自动合并tick（10秒后）
            task_board_next_auto_merge_tick_at_ms: init_ms.saturating_add(10_000),
            task_board_worktree_desired_capacity: None,
            // 日志刷新和扫描游标
            task_board_last_log_flush_at_ms: 0,
            task_board_log_scan_cursor: 0,
            task_board_timeout_scan_cursor: 0,
            task_board_schedule_scan_cursor: 0,

            // ========== 任务板UI状态 ==========
            task_board_executor_popover: false,
            task_board_bulk_executor_popover: false,
            task_board_bulk_model_popover: false,
            task_board_worktree_maintenance_in_flight: false,
            task_board_worktree_snapshot_loading: false,
            task_board_worktree_slot_recycle_in_flight: false,
            task_board_worktree_snapshot: None,
            task_board_last_worktree_snapshot_at_ms: 0,
            task_board_worktree_pixel_office: cfg
                .get("task_board_worktree_pixel_office")
                .and_then(|v: &serde_json::Value| v.as_bool())
                .unwrap_or(false),
            task_board_context_menu: None,
            task_board_desc_editor: iced::widget::text_editor::Content::new(),
            task_board_prompt_editor: iced::widget::text_editor::Content::new(),
            form_prompt: FormPromptState::default(),
            task_board_logs_editor: iced::widget::text_editor::Content::new(),
            task_board_logs_editor_id: iced::widget::Id::new("task_board_logs_editor"),
            task_board_logs_auto_scroll: true,
            task_board_logs_context_menu_open: false,
            task_board_logs_context_menu_pos: None,
            task_board_logs_scroll_top_line: 0.0,
            task_board_logs_scroll_remainder: 0.0,
            task_board_logs_viewport_height: 0.0,
            task_board_model_popover: false,

            // ========== 任务板行为配置 ==========
            task_board_clear_prompt_after_create: cfg
                .get("task_board_clear_prompt_after_create")
                .and_then(|v: &serde_json::Value| v.as_bool())
                .unwrap_or(true),
            task_board_close_after_create: cfg
                .get("task_board_close_after_create")
                .and_then(|v: &serde_json::Value| v.as_bool())
                .unwrap_or(true),
            task_board_close_after_edit: cfg
                .get("task_board_close_after_edit")
                .and_then(|v: &serde_json::Value| v.as_bool())
                .unwrap_or(true),
            task_board_create_submit_success: false,
            task_board_edit_submit_success: false,
        }
    }
}

impl State {
    pub fn set_detail_sidebar_collapsed(&mut self, collapsed: bool) {
        self.detail_sidebar.collapsed = collapsed;
        if collapsed {
            let content = self
                .detail_layout
                .iter()
                .find_map(|(&pane, detail)| matches!(detail, DetailPane::Content).then_some(pane));
            if let Some(content) = content {
                self.detail_layout.maximize(content);
            }
        } else {
            self.detail_layout.restore();
        }
    }

    pub fn apply_preferences(&mut self, cfg: &serde_json::Value) {
        if let Some(preferences) = cfg.get(crate::detail::SIDEBAR_PREFS_KEY) {
            self.detail_sidebar = serde_json::from_value(preferences.clone()).unwrap_or_default();
            self.set_detail_sidebar_collapsed(self.detail_sidebar.collapsed);
        }
        if let Some(preferences) = cfg.get(crate::detail::subtasks::DISPLAY_PREFS_KEY)
            && let Ok(preferences) = serde_json::from_value(preferences.clone())
        {
            self.subtask_display = preferences;
        }
        for (key, setting) in [
            ("task_board_worktree_pixel_office", &mut self.task_board_worktree_pixel_office),
            (
                "task_board_clear_prompt_after_create",
                &mut self.task_board_clear_prompt_after_create,
            ),
            ("task_board_close_after_create", &mut self.task_board_close_after_create),
            ("task_board_close_after_edit", &mut self.task_board_close_after_edit),
        ] {
            if let Some(value) = cfg.get(key).and_then(serde_json::Value::as_bool) {
                *setting = value;
            }
        }
    }
}

impl State {
    pub fn work_display_mode(&self) -> TaskBoardViewMode {
        self.work_project.as_ref().map_or_else(
            || self.builtin_work_display.as_ref().map_or(self.task_board_view_mode, |display| display.mode),
            |project| project.mode,
        )
    }

    pub fn work_display_mode_mut(&mut self) -> &mut TaskBoardViewMode {
        match &mut self.work_project {
            Some(project) => &mut project.mode,
            None => match &mut self.builtin_work_display {
                Some(display) => &mut display.mode,
                None => &mut self.task_board_view_mode,
            },
        }
    }

    pub fn work_display_profiles(&self) -> &WorkDisplayProfiles {
        self.work_project.as_ref().map_or_else(
            || self.builtin_work_display.as_ref()
                .map_or(&self.work_display, |display| &display.options),
            |project| &project.display,
        )
    }

    pub fn work_display_profiles_mut(&mut self) -> &mut WorkDisplayProfiles {
        match &mut self.work_project {
            Some(project) => &mut project.display,
            None => match &mut self.builtin_work_display {
                Some(display) => &mut display.options,
                None => &mut self.work_display,
            },
        }
    }

    pub fn work_display_options(&self) -> &WorkDisplay {
        self.work_display_profiles().get(self.work_display_mode())
    }

    pub fn work_status_filtered(&self) -> bool {
        self.work_view.has_status_filter() || self.work_filter.has_status_filter()
    }

    pub fn clear_work_project_snapshots(&mut self) {
        self.work_project_snapshots.clear();
        self.work_projects_request = None;
        self.work_projects_load_failed = false;
    }

    pub fn work_task_visible(&self, project: &str, task: &desktop_task_model::Task, configured_agent: bool) -> bool {
        self.task_visible_in_work_view(
            task,
            &self.task_board_settings,
            &self.task_parent_ids,
            self.personal_tasks.get(project).map(Vec::as_slice).unwrap_or_default(),
            self.work_filter_context(task, configured_agent),
        )
    }

    pub fn work_project_task_visible(
        &self,
        project: &WorkProjectSnapshot,
        task: &desktop_task_model::Task,
        configured_agent: bool,
    ) -> bool {
        self.task_visible_in_work_view(
            task,
            &project.settings,
            &project.task_parent_ids,
            &project.personal_task_ids,
            project.filter_context(task, configured_agent),
        )
    }

    fn task_visible_in_work_view(
        &self,
        task: &desktop_task_model::Task,
        settings: &desktop_task_model::TaskBoardSettings,
        parents: &HashMap<String, String>,
        personal: &[String],
        context: WorkFilterContext<'_>,
    ) -> bool {
        let mode = self.work_display_mode();
        let display = self.work_display_options();
        let in_visible_column = !display.has_status_columns(mode)
            || !display.hidden_statuses.contains(&task.status)
            || self.work_status_filtered();
        in_visible_column
            && (display.show_subtasks || !parents.contains_key(&task.id))
            && settings.workflow()
                .or_else(|| desktop_task_model::task_workflow_by_id(desktop_task_model::DEFAULT_TASK_WORKFLOW_ID))
                .is_some_and(|workflow| {
                    self.work_view.matches_scope(task, &workflow, personal, context)
                        && (mode != TaskBoardViewMode::Gantt
                        || crate::work_gantt::task_visible(task, &workflow, display.gantt_show_completed))
                        && self.work_filter.matches(task, &workflow, context)
                })
    }

    pub fn work_task_unread(&self, id: &str) -> bool {
        !self.work_read_task_ids.contains(id)
    }

    pub fn task_followers<'a>(&'a self, task: &'a desktop_task_model::Task) -> &'a [String] {
        if let Some(followers) = task.follower_ids.as_deref() {
            return followers;
        }
        self.work_viewer_id.as_ref()
            .filter(|viewer| self.work_subscriptions.get(*viewer).is_some_and(|ids| ids.contains(&task.id)))
            .map(std::slice::from_ref)
            .unwrap_or_default()
    }

    pub fn work_task_subscribed(&self, task: &desktop_task_model::Task) -> bool {
        self.work_viewer_id.as_ref().is_some_and(|viewer| self.task_followers(task).contains(viewer))
    }

    pub fn work_filter_context(&self, task: &desktop_task_model::Task, configured_agent: bool) -> WorkFilterContext<'_> {
        WorkFilterContext {
            unread: self.work_task_unread(&task.id),
            viewed_at_ms: self.work_viewed_at_ms.get(&task.id).copied(),
            project_id: self.work_snapshot_project_id.as_deref(),
            project_progress: self.work_project_progress,
            viewer_id: self.work_viewer_id.as_deref(),
            configured_agent,
            subscribed: self.work_task_subscribed(task),
        }
    }

    pub fn work_task_matches(&self, project: &str, view: crate::work_views::BuiltinWorkView, task: &desktop_task_model::Task) -> bool {
        let workflow = self.task_board_settings.workflow()
            .or_else(|| desktop_task_model::task_workflow_by_id(desktop_task_model::DEFAULT_TASK_WORKFLOW_ID));
        let personal = self.personal_tasks.get(project).map(Vec::as_slice).unwrap_or_default();
        workflow.is_some_and(|workflow| {
            view.matches_scope(task, &workflow, personal, self.work_filter_context(task, false))
        })
    }

    pub fn work_sidebar_view_expanded(&self, view: &SidebarWorkView) -> bool {
        self.work_sidebar_view_expansion.get(view).copied()
            .unwrap_or(matches!(view, SidebarWorkView::Saved(_)))
    }
    pub fn close_list_bulk_picker(&mut self) {
        self.list_bulk_picker = None;
        self.list_bulk_query.clear();
        self.list_bulk_calendar_month = None;
        self.list_bulk_property_text = iced::widget::text_editor::Content::new();
        self.list_bulk_property_draft = None;
    }

    pub fn switch_work_view(&mut self, view: BuiltinWorkView) {
        self.work_view = view;
        self.builtin_work_display = view.default_sort().map(|sort| {
            let mut profiles = self.work_display.clone();
            for mode in [
                TaskBoardViewMode::Detailed,
                TaskBoardViewMode::Kanban,
                TaskBoardViewMode::List,
                TaskBoardViewMode::Table,
                TaskBoardViewMode::Swimlane,
                TaskBoardViewMode::Gantt,
            ] {
                let display = profiles.get_mut(mode);
                display.sort = sort.clone();
                display.ascending = false;
            }
            if view == BuiltinWorkView::DoneTasks {
                profiles.get_mut(TaskBoardViewMode::Gantt).gantt_show_completed = true;
            }
            let mode = if view.recent_sort().is_some() {
                let table = profiles.get_mut(TaskBoardViewMode::Table);
                table.table_grouping = TableGrouping::None;
                table.table_hierarchy = false;
                TaskBoardViewMode::Table
            } else {
                self.task_board_view_mode
            };
            SavedWorkDisplay { mode, options: profiles }
        });
        self.selected_work_view = None;
        self.work_filter = Default::default();
        self.work_advanced_filter = None;
        self.work_view_name.clear();
        self.work_view_name_editing = false;
        self.work_task_types.clear();
        self.work_task_type_excluded = false;
        self.work_status_input.clear();
        self.work_status_excluded = false;
        self.work_filter_agent_running = None;
        self.work_unread_only = false;
        self.work_min_input.clear();
        self.work_max_input.clear();
        self.work_priority_levels.clear();
        self.work_priority_excluded = false;
        self.work_date_field = WorkDateField::default();
        self.work_date_range = None;
        self.work_date_calendar = None;
        self.work_scope_selections.clear();
        self.work_agent_input.clear();
        self.work_label_ids.clear();
        self.work_affected_version_ids.clear();
        self.work_affected_versions_excluded = false;
        self.work_affected_version_status = desktop_task_model::TaskVersionField::Affected.initial_status();
        self.work_release_ids.clear();
        self.work_releases_excluded = false;
        self.work_release_status = Default::default();
        self.work_module_ids.clear();
        self.work_labels_excluded = false;
        self.work_modules_excluded = false;
        self.work_property_values.clear();
        self.work_unset_properties.clear();
        self.work_search = None;
        self.work_toolbar_menu = None;
        self.work_sidebar_menu = None;
        self.work_table_columns_query = None;
        self.collapsed_work_groups.clear();
        self.task_table_hovered_row = None;
        self.task_board_selected_tasks.clear();
        self.close_list_bulk_picker();
        self.task_board_bulk_active_status = None;
        self.task_board_dragging = None;
        self.task_board_drag_pending = None;
        self.task_board_context_menu = None;
        self.task_board_bulk_model_popover = false;
        self.task_board_bulk_executor_popover = false;
    }
}

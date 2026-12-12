mod app_aux;

pub use app_aux::{CookieConfig, RecentProjectMeta, WebBookmark};
pub(crate) use app_aux::{
    ToastKind, WorkBrowserState, default_recent_project_session_auto_refresh,
    default_recent_project_session_refresh_interval_seconds,
};

use super::*;

pub use desktop_task_board::state::TaskBoardViewMode;

pub use desktop_chat_view::view_snapshot::ChatPanelMode;

pub use desktop_chat_view::trajectory::model::TrajectoryDetailsTab;

pub use desktop_session::message::chat::git_handoff::QuickMessageGitCommitAction;
pub(crate) use desktop_session::message::chat::git_handoff::QuickMessageHandoffState;

#[cfg(test)]
pub(crate) type UsageStepRawKey = SessionStepRawKey;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use desktop_navigation::components::startup_transition::NativeStartupState;

#[allow(dead_code)]
pub struct App {
    pub(crate) git: desktop_git_ui::state::State,
    pub(crate) usage_center: crate::app::views::usage::center::state::State,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) voice: crate::app::message::voice::State,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) media_jobs: crate::app::message::chat::media_jobs::State,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) chat_image_preview: crate::app::chat_image_preview::State,
    pub(crate) session_ui_projection: crate::app::session::ui_projection::SessionUiProjection,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) startup_state: NativeStartupState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) startup_started_at: std::time::Instant,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) startup_configuration: crate::app::impls::StartupConfiguration,
    pub(crate) navigation_workspace: desktop_navigation::panel::work_workspace::State,
    pub(crate) subagents: crate::app::subagents::State,
    pub(crate) navigation_mode: desktop_navigation::panel::workspace_mode::State,
    pub(crate) layout_drag: desktop_navigation::view_layout::drag::State,
    pub(crate) popover_visibility: desktop_chat_input::popovers::Visibility,
    pub(crate) navigation_panels: desktop_navigation::panel::settings::State,
    pub(crate) usage_panel: desktop_usage::panel::State,
    pub(crate) update_panel: desktop_update::panel::PanelState,
    pub(crate) main_tabs: crate::app::main_tabs::State,
    pub(crate) navigation_tabs: desktop_navigation::panel::tabs::State,
    pub(crate) resource_tabs: crate::app::resource_tabs::State,
    pub(crate) page_history: crate::app::page_history::State,
    pub(crate) companion_navigation: desktop_navigation::panel::companion::State,
    pub(crate) web_navigation: desktop_apps_ui::web::State,
    pub(crate) external_navigation: desktop_navigation::panel::external::State,
    pub(crate) navigation_sidebar: desktop_navigation::panel::work_sidebar::State,
    pub(crate) work_browser: WorkBrowserState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) work_browser_controller: crate::app::webview_runtime::WorkBrowserController,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) webview_downloads: crate::app::webview_runtime::download_tab::State,
    pub(crate) workspace_state: desktop_workspace::project_state::State<crate::app::Message>,
    pub(crate) project_order: crate::app::project_order::State,

    pub(crate) project_input: desktop_workspace::basic::InputState,
    pub(crate) project_find: desktop_workspace::project_message::find::FindState,
    pub(crate) session_state: desktop_session::session::state::State<desktop_chat_view::stream_render::StreamRenderState, crate::app::session::view_cache::SessionViewSnapshot>,

    pub(crate) acp_settings: AcpSettingsState,
    pub(crate) native_cli: crate::app::components::system_settings_acp::cli::State,
    pub(crate) mcp_settings: McpSettingsState,

    pub(crate) chat_view: desktop_chat_view::view_snapshot::SessionViewSnapshot<
        ActiveSessionViewState,
        ChatPanelMode,
    >,

    pub(crate) chat_interaction: desktop_chat_view::interaction::State,

    pub(crate) todo_state: desktop_chat_view::todo::State,

    pub(crate) window_size: (f32, f32),
    pub(crate) mobile_layout: MobileLayoutState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) desktop_layout_window_size: Option<(f32, f32)>,
    pub(crate) fullscreen_layout_settling: bool,
    pub(crate) startup_resize_checked: bool,
    pub(crate) window_position: (f32, f32),
    pub(crate) main_window_id: Option<iced::window::Id>,
    #[cfg(windows)]
    pub(crate) windows_title_bar: desktop_platform::windows_title_bar::Insets,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) cli_workbench: crate::app::cli_workbench::Workbench,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) terminal_ssh: crate::app::cli_workbench::Workbench,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) git_workbench: crate::app::git_workbench::Workbench,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) workbench_projects: crate::app::workbench_projects::State,
    pub(crate) released_main_windows: Vec<iced::window::Id>,
    pub(crate) task_pet_window_id: Option<iced::window::Id>,
    pub(crate) shutdown_requested: bool,
    pub(crate) desktop_preferences_persistence: crate::app::config::DesktopPreferencesPersistence,
    pub(crate) general_settings: desktop_settings_appearance::general_state::State,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) web_install: crate::app::web_install::State,
    pub(crate) desktop_update: crate::app::desktop_update::DesktopUpdate,

    pub(crate) open_external_platform: Option<RuntimePlatform>,
    pub(crate) file_manager: desktop_workspace::file_manager::FileManagerState,
    pub(crate) status_animation_frame: usize,

    pub(crate) model_popover_hover: Option<ModelPopoverHover>,

    pub(crate) search: desktop_search::State,

    pub(crate) project_editor: desktop_workspace::project_message::edit::Editor,
    pub terminal: TerminalState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) terminal_project_override: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) terminal_projects_collapsed: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) terminal_projects_layout: iced::widget::pane_grid::State<bool>,
    pub(crate) terminal_config_persistence:
        crate::app::message::terminal::config::ConfigPersistence,
    pub(crate) terminals_by_project: HashMap<String, TerminalState>,
    pub(crate) appearance: desktop_settings_appearance::theme_state::State,
    pub(crate) input_feedback: desktop_i18n::input::State,

    pub(crate) lifecycle: desktop_platform::lifecycle::State,

    pub(crate) preview_state: desktop_editor::preview::state::State,

    pub(crate) clipboard_state: desktop_navigation::clipboard::Feedback,

    pub(crate) pet_state: desktop_task_board::pet_state::State,

    pub(crate) task_pet_size_pending: Option<crate::app::config::PreferencesScope>,

    pub(crate) file_search_scroll_id: Id,
    pub(crate) slash_palette_scroll_id: Id,

    pub(crate) archived_chats: ArchivedChatsState,
    pub(crate) worktree_settings: WorktreeSettingsState,

    pub(crate) provider_settings: ProviderSettingsState,
    pub(crate) model_settings: ModelSettingsState,
    pub(crate) embedding_routes_settings: EmbeddingRoutesSettingsState,
    pub(crate) model_routes_settings: ModelRoutesSettingsState,
    pub(crate) query_classification_settings: QueryClassificationSettingsState,
    pub(crate) cron_settings: CronSettingsState,
    pub(crate) scheduler_settings: SchedulerSettingsState,
    pub(crate) hooks_settings: HooksSettingsState,
    pub(crate) skills_settings: SkillsSettingsState,
    pub(crate) web_search_settings: WebSearchSettingsState,
    pub(crate) browser_settings: BrowserSettingsState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) computer_control_settings: ComputerControlSettingsState,
    pub(crate) http_request_settings: HttpRequestSettingsState,
    pub(crate) gateway_settings: GatewaySettingsState,
    pub(crate) apps_catalog: AppsCatalogState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) agent_apps_auth: super::agent_apps_auth::State,
    pub(crate) app_providers: super::app_providers::list::ListState,
    pub(crate) gateway_client_settings: GatewayClientSettingsState,
    pub(crate) agents_settings: AgentsSettingsState,
    pub(crate) cost_settings: CostSettingsState,
    pub(crate) memory_settings: MemorySettingsState,
    pub(crate) channels_settings: ChannelsSettingsState,
    pub(crate) reliability_settings: ReliabilitySettingsState,
    pub(crate) multimodal_settings: MultimodalSettingsState,
    pub(crate) security_settings: SecuritySettingsState,
    pub(crate) autonomy_settings: AutonomySettingsState,
    pub(crate) autonomy_save_in_flight: bool,
    pub(crate) autonomy_save_pending: bool,
    pub(crate) observability_settings: ObservabilitySettingsState,
    pub(crate) storage_settings: StorageSettingsState,
    pub(crate) proxy_settings: ProxySettingsState,
    pub(crate) tunnel_settings: TunnelSettingsState,
    pub(crate) themes_settings: ThemesSettingsState,

    pub(crate) file_tree_interaction: desktop_workspace::interaction::InteractionState,
    pub(crate) input_suggestions: desktop_chat_input::input_panel::suggestions::State,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) lsp_events: Option<std::sync::mpsc::Receiver<LspEvent>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) lsp_event_sender: Option<std::sync::mpsc::Sender<LspEvent>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) lsp_manager: Option<LspServiceManager>,

    pub(crate) focus_area: FocusArea,

    pub knowledge: KnowledgeUiState,
    pub workflow_state: crate::apps::workflow::state::WorkflowState,


    pub cursor_position: Point,

    pub spinner_frame: usize,
    pub(crate) notification_state: desktop_navigation::message::notification::OwnedState,

    pub(crate) toast_state: desktop_ui_controls::toast::State,

    pub(crate) account: AccountState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) expert_hub: crate::app::skill_hub::ExpertHubState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) digital_employees: crate::app::digital_employees::State,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) shiju_apps: crate::app::shiju_apps::ShijuAppsState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) shiju_app_preview: Option<crate::app::shiju_apps::preview::Preview>,
    pub(in crate::app) task_property_settings: crate::app::components::system_settings::task_settings::properties::State,
    pub(in crate::app) task_label_settings: crate::app::components::system_settings::task_settings::labels::State,
    pub(in crate::app) task_release_settings: crate::app::components::system_settings::task_settings::releases::State,
    pub(in crate::app) task_module_settings: crate::app::components::system_settings::task_settings::modules::State,
    pub(in crate::app) task_settings_project: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::app) task_settings_sidebar: crate::app::components::system_settings::task_settings::sidebar::Layout,
    pub workflow_manager: crate::app::views::workflow_manager::WorkflowManagerState,
    pub task_board: desktop_task_board::state::State,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) task_quick_actions: crate::app::message::task_quick_actions::State,
}

#[cfg(test)]
#[path = "app_state_tests.rs"]
mod app_state_tests;

#[cfg(test)]
mod chrome_fields_tests;

#[cfg(test)]
mod core_fields_tests;

#[cfg(test)]
mod fields_navigation_tests;

#[cfg(test)]
mod fields_task_board_tests;

#[cfg(test)]
mod fields_workspace_tests;

#[cfg(test)]
mod git_fields_tests;

#[cfg(test)]
mod settings_preview_fields_tests;

#[cfg(test)]
mod workspace_task_fields_tests;

#[cfg(test)]
pub(crate) use app_aux::Notification;
#[cfg(test)]
pub(crate) use app_aux::Toast;

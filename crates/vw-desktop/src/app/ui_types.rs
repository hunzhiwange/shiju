use crate::app::message;

pub use desktop_navigation::ui_types::{
    ClipboardShortcutKind, FocusArea, Screen, SettingsTab, TodoPanelPlacement,
};

#[derive(Debug, Clone)]
pub enum Message {
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(private_interfaces)]
    CliWorkbench(Box<crate::app::cli_workbench::Event>),
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(private_interfaces)]
    GitWorkbench(Box<crate::app::git_workbench::Event>),
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(private_interfaces)]
    WorkbenchProjects(Box<crate::app::workbench_projects::Event>),
    #[allow(private_interfaces)]
    ProjectOrdering(Box<crate::app::project_order::Event>),
    #[cfg(not(target_arch = "wasm32"))]
    Voice(Box<message::voice::Event>),
    #[cfg(not(target_arch = "wasm32"))]
    StartupCliServiceBootstrapped(Result<(), String>),
    #[cfg(not(target_arch = "wasm32"))]
    StartupFastPathReady,
    #[cfg(not(target_arch = "wasm32"))]
    StartupGatewaySnapshotLoaded(u64, Box<crate::app::impls::StartupGatewaySnapshot>),
    #[cfg(not(target_arch = "wasm32"))]
    StartupSessionsLoaded(u64, Box<crate::app::message::ProjectMessage>),
    StartupAppConfigLoaded(Result<Box<serde_json::Value>, String>),
    StartupSystemSettingsLoaded(Result<Box<config_ui::AppSystemSettingsConfig>, String>),
    StartupAgentConfigLoaded(Result<Box<config_aggregate::Config>, String>),
    StartupBrowserConfigLoaded(Result<Box<config_tools::BrowserConfig>, String>),
    BootstrapAppConfig(Result<Box<serde_json::Value>, String>),
    ScopedBootstrapAppConfig(
        Box<(crate::app::config::PreferencesScope, Result<serde_json::Value, String>)>,
    ),
    BootstrapSystemSettings(Result<Box<config_ui::AppSystemSettingsConfig>, String>),
    BootstrapBrowserConfig(Result<Box<config_tools::BrowserConfig>, String>),
    BootstrapAcpAgentsLoaded(Result<Vec<String>, String>),
    BootstrapArchivedSessions(Result<Box<std::collections::HashSet<String>>, String>),
    ExternalAppsLoaded(Result<Box<gateway_desktop_settings::ExternalAppsStateDto>, String>),
    SessionPreviewsLoaded(Result<Vec<crate::app::models::ChatSessionMeta>, String>),
    ProjectChatPreferencesLoaded(
        Box<(
            crate::app::config::ProjectPreferencesScope,
            u64,
            Result<Option<crate::app::config::ChatModelPreferences>, String>,
        )>,
    ),
    ProjectChatPreferencesSaved(
        Box<crate::app::config::ProjectPreferencesScope>,
        Result<(), String>,
    ),
    SessionDetailsHovered {
        session_id: Box<String>,
        project_id: Box<String>,
        directory: Box<String>,
    },
    SessionDetailsLoaded(String, Box<crate::app::session::hover_details::SessionHoverDetails>),
    SessionPinsLoaded(u64, Result<Box<std::collections::HashSet<(String, String)>>, String>),
    DesktopPreferencesSaved(Box<crate::app::config::PreferencesScope>, Result<(), String>),
    SystemSettingsSaved(
        Box<crate::app::config::PreferencesScope>,
        crate::app::config::SystemSettingsSection,
        Result<(), String>,
    ),
    GatewayHealthTick,
    GatewayHealthChecked(Vec<(String, bool)>),
    #[allow(private_interfaces)]
    Account(Box<message::AccountMessage>),
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(private_interfaces)]
    DigitalEmployees(Box<crate::app::digital_employees::Event>),
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(private_interfaces)]
    ShijuApps(Box<message::ShijuAppsMessage>),
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(private_interfaces)]
    ShijuAppPreview(Box<crate::app::shiju_apps::preview::Event>),
    #[cfg(not(target_arch = "wasm32"))]
    EmbeddedWebviewMainWindowUnavailable(iced::window::Id),
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(private_interfaces)]
    SkillHub(Box<message::SkillHubMessage>),
    Project(Box<message::ProjectMessage>),
    View(Box<message::ViewMessage>),
    Search(message::SearchMessage),
    Settings(Box<message::SettingsMessage>),
    ProjectWorktrees(Box<desktop_settings_workspace::messages::WorktreeSettingsMessage>),
    TaskSettingsProjectSelected(String),
    TaskLabelSettings(Box<crate::app::components::system_settings::task_settings::labels::Event>),
    TaskReleaseSettings(
        Box<crate::app::components::system_settings::task_settings::releases::Event>,
    ),
    TaskModuleSettings(Box<crate::app::components::system_settings::task_settings::modules::Event>),
    TaskPropertySettings(
        Box<crate::app::components::system_settings::task_settings::properties::Event>,
    ),
    Terminal(Box<message::TerminalMessage>),
    #[cfg(not(target_arch = "wasm32"))]
    TerminalGroup(u64, Box<Message>),
    Git(Box<message::GitMessage>),
    Chat(Box<message::ChatMessage>),
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(private_interfaces)]
    ChatImagePreview(Box<crate::app::chat_image_preview::Event>),
    #[cfg(target_os = "macos")]
    #[allow(private_interfaces)]
    ChatVideo(Box<crate::app::chat_video::Event>),
    Preview(Box<message::PreviewMessage>),
    PreviewIoFinished {
        project_path: Option<String>,
        load_tab_id: Option<Box<iced::widget::Id>>,
        message: Box<message::PreviewMessage>,
    },
    PreviewAutoSaveDue {
        project_path: Option<String>,
        tab_id: Box<iced::widget::Id>,
        revision: u64,
    },
    PreviewEditorUnfocused {
        project_path: Option<String>,
        tab_id: Box<iced::widget::Id>,
    },
    Editor(Box<message::EditorMessage>),
    Knowledge(Box<message::KnowledgeToolMessage>),
    WorkflowTool(Box<crate::apps::workflow::WorkflowMessage>),
    WorkflowManager(Box<message::WorkflowManagerMessage>),
    Notification(Box<message::NotificationMessage>),
    TaskBoard(Box<message::TaskBoardMessage>),
    ForTaskBoard(Option<u64>, Box<Message>),
    #[cfg(not(target_arch = "wasm32"))]
    TaskQuickActions(Box<message::task_quick_actions::Event>),
    #[cfg(target_os = "macos")]
    NativeMenu(crate::app::native_menu::NativeMenuAction),
    #[cfg(not(target_arch = "wasm32"))]
    PreviewLspTick,
    CopyShortcut,
    CutShortcut,
    PasteShortcut,
    ClipboardShortcutRouted {
        kind: ClipboardShortcutKind,
        input_focused: bool,
    },
    CopyCode(String),
    SampleScreenColor(crate::app::components::color_picker::ScreenColorAction),
    ChatMarkdownSelectionChanged {
        session_id: Box<String>,
        message_idx: usize,
        text_idx: usize,
        text: Option<Box<String>>,
    },
    CopyChatMessage {
        session_id: String,
        message_idx: usize,
    },
    CopyFile(String),
    CopyFileLoaded(Result<String, ()>),
    ClipboardCopyFinished {
        hash: u64,
        result: Result<(), String>,
    },
    CopyDone,
    CopyFeedbackExpired(u64),
    CloseError,
    FrostedWallpaperReady {
        key: Box<desktop_theme::FrostedCacheKey>,
        handle: Box<iced::widget::image::Handle>,
    },
    AmbientGlowTick,
    None,
    Batch(Vec<Message>),
    ForWindow(iced::window::Id, Box<Message>),
    ForPane(Box<iced::widget::Id>, String, Box<Message>),
}

pub use desktop_git_ui::DiffTheme;

#[cfg(test)]
#[path = "ui_types_tests.rs"]
mod ui_types_tests;

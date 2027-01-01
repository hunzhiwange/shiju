#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusArea {
    None,
    Preview,
    Terminal,
}

pub use desktop_ui_controls::todo_panel::TodoPanelPlacement;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardShortcutKind {
    Copy,
    Cut,
    Paste,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Settings,
    SettingsJson,
    Files,
    Projects,
    Sessions,
}

impl SettingsTab {
    #[allow(dead_code)]
    pub(crate) fn all() -> [SettingsTab; 3] {
        [SettingsTab::Settings, SettingsTab::Files, SettingsTab::Projects]
    }
}

impl std::fmt::Display for SettingsTab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SettingsTab::Settings => write!(f, "设置"),
            SettingsTab::SettingsJson => write!(f, "JSON配置"),
            SettingsTab::Files => write!(f, "文件管理器"),
            SettingsTab::Projects => write!(f, "项目管理器"),
            SettingsTab::Sessions => write!(f, "历史会话"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Project,
    Preview,
    #[cfg(not(target_arch = "wasm32"))]
    CliWorkbench,
    #[cfg(not(target_arch = "wasm32"))]
    GitWorkbench,
    Usage,
    Knowledge,
    WorkflowTool,
    WorkflowManager,
    ThirdPartyAgents,
    AgentManagement(desktop_ui_controls::settings_navigation::AgentManagementPage),
    TaskBoard,
    Cron,
    Projects,
    #[cfg(not(target_arch = "wasm32"))]
    DigitalEmployees,
    #[cfg(not(target_arch = "wasm32"))]
    ShijuApps,
    #[cfg(not(target_arch = "wasm32"))]
    WebviewDownloads,
    #[cfg(not(target_arch = "wasm32"))]
    WebviewPasswords,
    #[cfg(not(target_arch = "wasm32"))]
    WebviewBookmarks,
    #[cfg(not(target_arch = "wasm32"))]
    ShijuSkills,
    #[cfg(not(target_arch = "wasm32"))]
    ExpertHub,
}

impl Screen {
    pub fn visible(self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if matches!(self, Self::DigitalEmployees | Self::ShijuSkills | Self::ShijuApps) {
            return desktop_ui_controls::shiju_cloud_enabled();
        }
        true
    }

    pub fn shows_workspace_session_sidebar(self) -> bool {
        match self {
            Self::Cron | Self::Projects | Self::AgentManagement(_) => true,
            #[cfg(not(target_arch = "wasm32"))]
            Self::DigitalEmployees | Self::ExpertHub | Self::ShijuSkills | Self::ShijuApps => true,
            _ => false,
        }
    }
}

#[cfg(test)] #[path="ui_types_tests.rs"] mod tests;

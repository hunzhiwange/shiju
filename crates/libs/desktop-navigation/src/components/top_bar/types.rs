use crate::ui_types::Screen;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkspaceMode {
    Code,
    #[default]
    Work,
}

impl WorkspaceMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Work => "work",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "code" => Some(Self::Code),
            "work" => Some(Self::Work),
            _ => None,
        }
    }

    pub fn from_config(value: Option<&str>) -> Self {
        value.and_then(Self::parse).unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppTab {
    pub id: String,
    pub title: String,
    pub screen: Screen,
    pub project_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[derive(Default)]
pub enum TopBarGatewayTab {
    #[default]
    Gateway,
    Mcp,
    Lsp,
    Plugins,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExternalOpenApp {
    Finder,
    VSCode,
    Cursor,
    Trae,
    Windsurf,
    Kiro,
    Zed,
    TextMate,
    Antigravity,
    Terminal,
    ITerm2,
    Ghostty,
    Xcode,
    AndroidStudio,
    PowerShell,
    SublimeText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuntimePlatform {
    MacOs,
    Windows,
    Linux,
}

impl RuntimePlatform {
    pub fn from_gateway_str(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "macos" | "darwin" | "mac" => Some(Self::MacOs),
            "windows" | "win32" => Some(Self::Windows),
            "linux" => Some(Self::Linux),
            _ => None,
        }
    }

    pub fn current_target() -> Option<Self> {
        #[cfg(target_os = "macos")]
        {
            Some(Self::MacOs)
        }

        #[cfg(windows)]
        {
            return Some(Self::Windows);
        }

        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "macos"), not(windows)))]
        {
            return Some(Self::Linux);
        }

        #[cfg(target_arch = "wasm32")]
        {
            None
        }
    }

    pub const fn file_manager_label(self) -> &'static str {
        match self {
            Self::MacOs => "Finder",
            Self::Windows => "File Explorer",
            Self::Linux => "File Manager",
        }
    }
}

impl ExternalOpenApp {
    pub fn as_str(&self) -> &'static str {
        match self {
            ExternalOpenApp::Finder => "finder",
            ExternalOpenApp::VSCode => "vscode",
            ExternalOpenApp::Cursor => "cursor",
            ExternalOpenApp::Trae => "trae",
            ExternalOpenApp::Windsurf => "windsurf",
            ExternalOpenApp::Kiro => "kiro",
            ExternalOpenApp::Zed => "zed",
            ExternalOpenApp::TextMate => "textmate",
            ExternalOpenApp::Antigravity => "antigravity",
            ExternalOpenApp::Terminal => "terminal",
            ExternalOpenApp::ITerm2 => "iterm2",
            ExternalOpenApp::Ghostty => "ghostty",
            ExternalOpenApp::Xcode => "xcode",
            ExternalOpenApp::AndroidStudio => "android-studio",
            ExternalOpenApp::PowerShell => "powershell",
            ExternalOpenApp::SublimeText => "sublime-text",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ExternalOpenApp::Finder => "文件管理器",
            ExternalOpenApp::VSCode => "VS Code",
            ExternalOpenApp::Cursor => "Cursor",
            ExternalOpenApp::Trae => "Trae",
            ExternalOpenApp::Windsurf => "Windsurf",
            ExternalOpenApp::Kiro => "Kiro",
            ExternalOpenApp::Zed => "Zed",
            ExternalOpenApp::TextMate => "TextMate",
            ExternalOpenApp::Antigravity => "Antigravity",
            ExternalOpenApp::Terminal => "Terminal",
            ExternalOpenApp::ITerm2 => "iTerm2",
            ExternalOpenApp::Ghostty => "Ghostty",
            ExternalOpenApp::Xcode => "Xcode",
            ExternalOpenApp::AndroidStudio => "Android Studio",
            ExternalOpenApp::PowerShell => "PowerShell",
            ExternalOpenApp::SublimeText => "Sublime Text",
        }
    }
}

impl WorkspaceMode {
    pub fn chat_fullscreen(self, code: bool, work: bool) -> bool {
        match self { Self::Code => code, Self::Work => work }
    }
}

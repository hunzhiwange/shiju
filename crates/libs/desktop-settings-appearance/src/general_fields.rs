use desktop_editor::components::editor_settings_fields::fields as editor_fields;
use desktop_ui_controls::settings_navigation::GeneralSettingsTab;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeneralSettingField {
    pub label: &'static str,
    pub tab: GeneralSettingsTab,
    pub id: &'static str,
    pub keywords: &'static [&'static str],
}

pub const LAUNCH_ON_LOGIN: GeneralSettingField = GeneralSettingField {
    label: "开机启动",
    tab: GeneralSettingsTab::Interface,
    id: "general-settings-launch-on-login",
    keywords: &["startup", "launch at login"],
};
pub const CLOSE_TO_TRAY: GeneralSettingField = GeneralSettingField {
    label: "关闭到托盘",
    tab: GeneralSettingsTab::Interface,
    id: "general-settings-close-to-tray",
    keywords: &["后台运行", "tray"],
};
pub const SHIJU_CLOUD: GeneralSettingField = GeneralSettingField {
    label: "启用识矩云服务",
    tab: GeneralSettingsTab::Interface,
    id: "general-settings-shiju-cloud",
    keywords: &["shiju.cloud", "cloud", "云服务"],
};
pub const LANGUAGE: GeneralSettingField = GeneralSettingField {
    label: "语言",
    tab: GeneralSettingsTab::Interface,
    id: "general-settings-language",
    keywords: &["locale", "界面语言"],
};
pub const TASK_NOTIFICATION: GeneralSettingField = GeneralSettingField {
    label: "任务完成通知",
    tab: GeneralSettingsTab::Interface,
    id: "general-settings-task-notification",
    keywords: &["notification"],
};
pub const CHAT_TIMEZONE: GeneralSettingField = GeneralSettingField {
    label: "时区",
    tab: GeneralSettingsTab::Interface,
    id: "general-settings-chat-timezone",
    keywords: &["timezone"],
};
pub const VISUAL_QUALITY_MODE: GeneralSettingField = GeneralSettingField {
    label: "渲染质量",
    tab: GeneralSettingsTab::Interface,
    id: "general-settings-visual-quality-mode",
    keywords: &[
        "quality",
        "blur",
        "glass",
        "transparency",
        "极致玻璃",
        "平衡流畅",
        "降低透明度",
        "视觉质感与性能",
    ],
};
pub const WINDOW_BACKDROP_MODE: GeneralSettingField = GeneralSettingField {
    label: "窗口原生毛玻璃",
    tab: GeneralSettingsTab::Interface,
    id: "general-settings-window-backdrop-mode",
    keywords: &["backdrop", "vibrancy", "mica", "acrylic", "liquid glass", "毛玻璃", "跟随主题"],
};
pub const AMBIENT_GLOW: GeneralSettingField = GeneralSettingField {
    label: "输入舱微光氛围",
    tab: GeneralSettingsTab::Interface,
    id: "general-settings-ambient-glow",
    keywords: &["ambient", "glow", "stardust", "微光", "星尘", "氛围"],
};
pub const TERMINAL_SHELL: GeneralSettingField = GeneralSettingField {
    label: "终端 Shell",
    tab: GeneralSettingsTab::Terminal,
    id: "general-settings-terminal-shell",
    keywords: &[],
};
pub const TERMINAL_THEME: GeneralSettingField = GeneralSettingField {
    label: "终端主题",
    tab: GeneralSettingsTab::Terminal,
    id: "general-settings-terminal-theme",
    keywords: &[],
};
pub const TERMINAL_FONT: GeneralSettingField = GeneralSettingField {
    label: "终端字体",
    tab: GeneralSettingsTab::Terminal,
    id: "general-settings-terminal-font",
    keywords: &[],
};
pub const TERMINAL_FONT_SIZE: GeneralSettingField = GeneralSettingField {
    label: "字体大小",
    tab: GeneralSettingsTab::Terminal,
    id: "general-settings-terminal-font-size",
    keywords: &[],
};
pub const EDITOR_FOLLOW_THEME: GeneralSettingField = GeneralSettingField {
    label: editor_fields::EDITOR_FOLLOW_THEME.label,
    tab: GeneralSettingsTab::Editor,
    id: editor_fields::EDITOR_FOLLOW_THEME.id,
    keywords: &[],
};
pub const EDITOR_THEME: GeneralSettingField = GeneralSettingField {
    label: editor_fields::EDITOR_THEME.label,
    tab: GeneralSettingsTab::Editor,
    id: editor_fields::EDITOR_THEME.id,
    keywords: &[],
};
pub const EDITOR_FONT_SIZE: GeneralSettingField = GeneralSettingField {
    label: editor_fields::EDITOR_FONT_SIZE.label,
    tab: GeneralSettingsTab::Editor,
    id: editor_fields::EDITOR_FONT_SIZE.id,
    keywords: &[],
};
pub const EDITOR_LINE_HEIGHT: GeneralSettingField = GeneralSettingField {
    label: editor_fields::EDITOR_LINE_HEIGHT.label,
    tab: GeneralSettingsTab::Editor,
    id: editor_fields::EDITOR_LINE_HEIGHT.id,
    keywords: &[],
};
pub const EDITOR_AUTO_LINE_HEIGHT: GeneralSettingField = GeneralSettingField {
    label: editor_fields::EDITOR_AUTO_LINE_HEIGHT.label,
    tab: GeneralSettingsTab::Editor,
    id: editor_fields::EDITOR_AUTO_LINE_HEIGHT.id,
    keywords: &[],
};
pub const FILE_TREE_SIDE: GeneralSettingField = GeneralSettingField {
    label: editor_fields::FILE_TREE_SIDE.label,
    tab: GeneralSettingsTab::Editor,
    id: editor_fields::FILE_TREE_SIDE.id,
    keywords: &["file tree", "changes", "sidebar", "Git 工作台", "工作空间文件", "侧栏"],
};
pub const AUTO_SAVE: GeneralSettingField = GeneralSettingField {
    label: editor_fields::AUTO_SAVE.label,
    tab: GeneralSettingsTab::Editor,
    id: editor_fields::AUTO_SAVE.id,
    keywords: &["preview auto save", "编辑器失焦时保存", "save when the editor loses focus"],
};
#[cfg(not(target_arch = "wasm32"))]
pub const EDITOR_LSP: GeneralSettingField = GeneralSettingField {
    label: editor_fields::EDITOR_LSP.label,
    tab: GeneralSettingsTab::Editor,
    id: editor_fields::EDITOR_LSP.id,
    keywords: &["language server"],
};

pub const ALL: &[&GeneralSettingField] = &[
    &LAUNCH_ON_LOGIN,
    &CLOSE_TO_TRAY,
    &SHIJU_CLOUD,
    &LANGUAGE,
    &TASK_NOTIFICATION,
    &CHAT_TIMEZONE,
    &VISUAL_QUALITY_MODE,
    &WINDOW_BACKDROP_MODE,
    &AMBIENT_GLOW,
    &TERMINAL_SHELL,
    &TERMINAL_THEME,
    &TERMINAL_FONT,
    &TERMINAL_FONT_SIZE,
    &EDITOR_FOLLOW_THEME,
    &EDITOR_THEME,
    &EDITOR_FONT_SIZE,
    &EDITOR_LINE_HEIGHT,
    &EDITOR_AUTO_LINE_HEIGHT,
    &FILE_TREE_SIDE,
    &AUTO_SAVE,
    #[cfg(not(target_arch = "wasm32"))]
    &EDITOR_LSP,
];

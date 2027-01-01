mod gateway_client;
mod preferences;
mod quick_messages;

pub use gateway_client::{GatewayClientServerConfig, GatewayClientSystemSettingsConfig};
use preferences::deserialize_timezone;
pub use preferences::{
    DEFAULT_TIMEZONE, DesktopLocale, PreviewAutoSaveMode, TuiKeybindingOverrideConfig,
    default_timezone, timezone_options,
};
use quick_messages::default_quick_messages;
pub use quick_messages::{
    QuickMessageConfig, QuickMessageGroup, QuickMessageKind,
    append_missing_builtin_general_quick_messages, append_missing_builtin_git_quick_messages,
    builtin_general_quick_messages, builtin_git_quick_messages,
    upgrade_legacy_quick_message_actions,
};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default, PartialEq)]
pub struct AppUiConfig {
    #[serde(default)]
    pub voice: config_voice::VoiceConfig,
    #[serde(default)]
    pub system_settings: AppSystemSettingsConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AppColorScheme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VisualQualityMode {
    Ultra,
    #[default]
    Balanced,
    ReducedTransparency,
}

impl VisualQualityMode {
    pub const ALL: [Self; 3] = [Self::Ultra, Self::Balanced, Self::ReducedTransparency];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WindowBackdropMode {
    #[default]
    FollowTheme,
    Off,
    NativeVibrancy,
}

impl WindowBackdropMode {
    pub const ALL: [Self; 3] = [Self::FollowTheme, Self::Off, Self::NativeVibrancy];
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct AppSystemSettingsConfig {
    #[serde(default)]
    pub desktop_locale: DesktopLocale,
    #[serde(default)]
    pub shiju_cloud_enabled: bool,
    #[serde(default)]
    pub gateway_client: GatewayClientSystemSettingsConfig,
    #[serde(default = "default_app_theme_name")]
    pub app_theme: String,
    /// Older configurations use the original brightness of the saved theme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_color_scheme: Option<AppColorScheme>,
    #[serde(default)]
    pub visual_quality_mode: VisualQualityMode,
    #[serde(default)]
    pub window_backdrop_mode: WindowBackdropMode,
    #[serde(default = "default_true")]
    pub ambient_glow_enabled: bool,
    #[serde(default = "default_timezone", deserialize_with = "deserialize_timezone")]
    pub timezone: String,
    #[serde(default)]
    pub task_completion_notification: bool,
    #[serde(default = "default_terminal_shell")]
    pub terminal_shell: String,
    #[serde(default = "default_terminal_theme")]
    pub terminal_theme: String,
    #[serde(default = "default_terminal_font_family")]
    pub terminal_font_family: String,
    #[serde(default = "default_terminal_font_size")]
    pub terminal_font_size: f32,
    #[serde(default = "default_true")]
    pub editor_follow_system_theme: bool,
    #[serde(default)]
    pub editor_file_tree_left: bool,
    #[serde(default = "default_editor_theme_name")]
    pub editor_theme: String,
    #[serde(default)]
    pub project_worktree_enabled: HashMap<String, bool>,
    #[serde(default = "default_editor_font_size")]
    pub editor_font_size: f32,
    #[serde(default = "default_editor_line_height")]
    pub editor_line_height: f32,
    #[serde(default = "default_false")]
    pub editor_auto_line_height: bool,
    #[serde(default)]
    pub preview_auto_save: PreviewAutoSaveMode,
    #[serde(default = "default_false")]
    pub lsp_enabled: bool,
    #[serde(default = "default_false")]
    pub dialogue_flow_show_reasoning_summary: bool,
    #[serde(default = "default_false")]
    pub dialogue_flow_expand_shell_tool_section: bool,
    #[serde(default = "default_false")]
    pub dialogue_flow_expand_edit_tool_section: bool,
    #[serde(default = "default_quick_messages")]
    pub quick_messages: Vec<QuickMessageConfig>,
    #[serde(default)]
    pub tui_keybindings: Vec<TuiKeybindingOverrideConfig>,
}

fn default_app_theme_name() -> String {
    "custom:shiju".to_string()
}

fn default_editor_theme_name() -> String {
    "Light".to_string()
}

fn default_terminal_shell() -> String {
    "zsh".to_string()
}

fn default_terminal_theme() -> String {
    "system".to_string()
}

fn default_terminal_font_family() -> String {
    "JetBrains Mono".to_string()
}

fn default_terminal_font_size() -> f32 {
    15.0
}

fn default_editor_font_size() -> f32 {
    16.0
}

fn default_editor_line_height() -> f32 {
    19.6
}

fn default_true() -> bool {
    true
}

fn default_false() -> bool {
    false
}

impl Default for AppSystemSettingsConfig {
    fn default() -> Self {
        Self {
            gateway_client: GatewayClientSystemSettingsConfig::default(),
            desktop_locale: DesktopLocale::default(),
            shiju_cloud_enabled: false,
            app_theme: default_app_theme_name(),
            app_color_scheme: None,
            visual_quality_mode: VisualQualityMode::default(),
            window_backdrop_mode: WindowBackdropMode::default(),
            ambient_glow_enabled: default_true(),
            timezone: default_timezone(),
            task_completion_notification: false,
            terminal_shell: default_terminal_shell(),
            terminal_theme: default_terminal_theme(),
            terminal_font_family: default_terminal_font_family(),
            terminal_font_size: default_terminal_font_size(),
            editor_follow_system_theme: default_true(),
            editor_file_tree_left: false,
            editor_theme: default_editor_theme_name(),
            project_worktree_enabled: HashMap::new(),
            editor_font_size: default_editor_font_size(),
            editor_line_height: default_editor_line_height(),
            editor_auto_line_height: default_false(),
            preview_auto_save: PreviewAutoSaveMode::default(),
            lsp_enabled: default_false(),
            dialogue_flow_show_reasoning_summary: default_false(),
            dialogue_flow_expand_shell_tool_section: default_false(),
            dialogue_flow_expand_edit_tool_section: default_false(),
            quick_messages: default_quick_messages(),
            tui_keybindings: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod visual_quality_tests;

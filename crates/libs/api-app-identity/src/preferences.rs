use super::AppId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppUserPreferences {
    #[serde(default)]
    pub app_order: Vec<String>,
    pub visible_apps: Vec<AppId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppHostPreferences {
    pub preferred_terminal: Option<String>,
    #[serde(default)]
    pub wsl_shells: Vec<AppWslPreference>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppWslPreference {
    pub app_id: AppId,
    pub shell: Option<String>,
    pub flag: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppPreferencesResult {
    pub user: AppUserPreferences,
    pub host: AppHostPreferences,
    pub restart_required: bool,
    #[serde(default)]
    pub capabilities: Option<AppPreferencesCapabilities>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", content = "value", rename_all = "snake_case", deny_unknown_fields)]
pub enum AppPreferencesPatch {
    User(AppUserPreferences),
    Host(AppHostPreferences),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppPreferencesCapabilities {
    pub terminals: Vec<String>,
    pub wsl_preferences: bool,
}

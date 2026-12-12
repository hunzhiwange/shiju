use super::AppId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AppInstallationId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AppInstallationEnvironment {
    Macos,
    Windows,
    Linux,
    Wsl { distribution: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppInstallationSource {
    Homebrew,
    Nvm,
    Volta,
    Fnm,
    Mise,
    Bun,
    Pnpm,
    Scoop,
    Pip,
    System,
    Native,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AppInstallationRuntimeStatus {
    Runnable,
    ExitedWithError {
        #[serde(rename = "exitCode")]
        exit_code: i32,
    },
    ProbeFailed {
        reason: AppInstallationProbeFailure,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppInstallationProbeFailure {
    SpawnFailed,
    Missing,
    PermissionDenied,
    DamagedInstallation,
    OutputTooLarge,
    TimedOut,
    Cancelled,
    InvalidVersionOutput,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInstallation {
    pub id: AppInstallationId,
    pub app_id: AppId,
    pub target_host_id: String,
    pub environment: AppInstallationEnvironment,
    pub path: String,
    pub real_path: Option<String>,
    pub source: AppInstallationSource,
    pub is_path_default: bool,
    pub version: Option<String>,
    pub runtime_status: AppInstallationRuntimeStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInstallationReport {
    pub installations: Vec<AppInstallation>,
}

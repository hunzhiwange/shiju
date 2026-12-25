use serde::{Deserialize, Serialize};
use vw_api_app_identity::{
    AppId, AppInstallationEnvironment, AppInstallationId, AppInstallationSource,
};
use vw_api_task::TaskStatus;
use vw_api_transport::TaskId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppLifecycleAction {
    Install,
    Update,
    Uninstall,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AppActionTarget {
    Environment {
        environment: AppInstallationEnvironment,
    },
    Installation {
        #[serde(rename = "installationId")]
        installation_id: AppInstallationId,
    },
    OpenCodeCliVersion {
        version: String,
        #[serde(rename = "installationId", default, skip_serializing_if = "Option::is_none")]
        installation_id: Option<AppInstallationId>,
    },
    NativeCliVersion {
        version: String,
        #[serde(rename = "installationId", default, skip_serializing_if = "Option::is_none")]
        installation_id: Option<AppInstallationId>,
    },
}

impl AppActionTarget {
    pub fn cli_version(&self) -> Option<(&str, Option<&AppInstallationId>)> {
        match self {
            Self::OpenCodeCliVersion { version, installation_id }
            | Self::NativeCliVersion { version, installation_id } => {
                Some((version, installation_id.as_ref()))
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenCodeCliStatus {
    pub installations: Vec<vw_api_app_identity::AppInstallation>,
    pub managed_installation: Option<AppInstallationId>,
    pub can_install: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeCliVersionMode {
    Selectable,
    FixedRelease,
    InPlace,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeCliStatus {
    pub entry: vw_api_app_identity::AppCatalogEntry,
    pub installations: Vec<vw_api_app_identity::AppInstallation>,
    pub managed_installation: Option<AppInstallationId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registered_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registered_installation: Option<AppInstallationId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workbench_installation: Option<AppInstallationId>,
    pub environment: AppInstallationEnvironment,
    pub version_mode: NativeCliVersionMode,
    pub can_install: bool,
    pub can_update: bool,
    pub manual_guidance: Vec<NativeCliManualGuidance>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NativeCliRegistrationRequest {
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeCliManualGuidance {
    pub installation_id: Option<AppInstallationId>,
    pub action: AppLifecycleAction,
    pub source: AppInstallationSource,
    pub command: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppActionPreviewRequest {
    pub app_id: AppId,
    pub action: AppLifecycleAction,
    pub target: AppActionTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AppActionPreviewId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppActionPreview {
    pub preview_id: AppActionPreviewId,
    pub request: AppActionPreviewRequest,
    pub source: AppInstallationSource,
    pub confirmation_required: bool,
    pub summary: String,
    pub display_command: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppActionSubmitRequest {
    pub preview_id: AppActionPreviewId,
    pub confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppActionExecutionResult {
    pub operation_id: TaskId,
    pub status: TaskStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppOperationStatus {
    pub operation_id: TaskId,
    pub status: TaskStatus,
    pub phase: AppOperationPhase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppOperationPhase {
    Queued,
    Preflight,
    Executing,
    Postflight,
    Terminal,
}

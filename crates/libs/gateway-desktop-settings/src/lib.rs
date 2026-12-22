pub mod note_files;
mod catalog;
pub use catalog::*;
mod skills;
pub use skills::{
    DesktopSkillSyncItem, DesktopSkillSyncRequest, DesktopSkillSyncStatus, SkillSyncTarget,
    global_skill_sync_directory,
};
mod plugins;
mod hooks;
mod external;
pub use external::FileManagerAction;
/// Indices refer to the list after all preceding edits in this revision.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct NoteChanges<E> {
    pub revision: u64,
    pub edits: Vec<E>,
}

pub mod memos;
pub mod stickies;
mod preferences;
pub use preferences::{OpenTab, SavedTab};
mod resource_tabs;
pub use resource_tabs::{PROJECT_RESOURCE_TABS_PREF_KEY, ProjectResourceTab};
mod service;
pub use service::{
    AcpInstallConsent, AcpInstallTerms, AcpInstallInstructions, AcpInstallProgress, AcpInstallReport, McpExtension, McpInstallAction,
    AcpPinnedVersion, AcpUpgradePolicy, AcpUpstreamCheck, AcpVersionInfo,
    AcpPythonInterpreter, AcpPythonStatus,
    McpInstallInstructions, McpInstallStatus,
};

pub const ACP_INSTALL_CANCELLED: &str = "ACP 安装已取消";
pub const OPEN_PROJECT_TABS_PREF_KEY: &str = "open_project_tabs";
pub const TASK_DETAIL_COMMENT_ONLY_PREF_KEY: &str = "task_detail_comment_only";
pub const TASK_DETAIL_REPLY_AGENT_PREF_KEY: &str = "task_detail_reply_agent";
pub const TASK_DETAIL_REPLY_MODEL_PREF_KEY: &str = "task_detail_reply_model";
pub const WORKBENCH_AGENT_LAUNCH_PREF_KEY: &str = "workbench_agent_launch";

#[derive(Debug, Clone)]
pub struct GatewayDesktopSettingsClient {
    transport: gateway_http::GatewayTransport,
}

impl GatewayDesktopSettingsClient {
    pub fn new(transport: gateway_http::GatewayTransport) -> Self {
        Self { transport }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod test_support;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod desktop_settings_api_tests;

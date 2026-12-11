//! 桌面设置、技能、插件及宿主集成领域客户端。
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
/// User-scoped, ordered list of `SavedTab` entries. Unnamed tabs keep their original format.
pub const OPEN_PROJECT_TABS_PREF_KEY: &str = "open_project_tabs";
pub const TASK_DETAIL_COMMENT_ONLY_PREF_KEY: &str = "task_detail_comment_only";
pub const TASK_DETAIL_REPLY_AGENT_PREF_KEY: &str = "task_detail_reply_agent";
pub const TASK_DETAIL_REPLY_MODEL_PREF_KEY: &str = "task_detail_reply_model";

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


pub(crate) use desktop_settings_network::app_init::state::{HttpRequestSettingsState};

pub(crate) use desktop_settings_agents::acp_state::AcpSettingsState;

pub use desktop_settings_mcp::state::McpSettingsTab;

pub(crate) use desktop_settings_mcp::management_state::McpSettingsState;

pub use desktop_settings_security::security_state::*;

pub(crate) use desktop_settings_security::app_init::state::AutonomySettingsState;

pub(crate) use desktop_settings_memory::state::StorageSettingsState;



pub(crate) use desktop_settings_network::app_init::state::{ProxySettingsState, TunnelSettingsState};

pub use desktop_settings_appearance::system_settings_themes::state::*;



pub(crate) use desktop_settings_runtime::state::{MultimodalSettingsState, ObservabilitySettingsState};

#[cfg(test)]
pub(crate) const AUTONOMY_LIST_KINDS: [AutonomyListKind; 6] = [
    AutonomyListKind::AllowedCommands,
    AutonomyListKind::ForbiddenPaths,
    AutonomyListKind::ShellEnvPassthrough,
    AutonomyListKind::AutoApprove,
    AutonomyListKind::AlwaysAsk,
    AutonomyListKind::AllowedRoots,
];

#[cfg(test)]
pub(crate) use desktop_settings_security::app_init::state::AutonomyListKind;
#[cfg(test)]
pub(crate) use desktop_settings_security::app_init::state::AutonomySettingsTab;

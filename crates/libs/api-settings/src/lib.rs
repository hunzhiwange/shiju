//! 运行时、安全与代理设置 API 契约。

pub mod settings;

pub use settings::{
    AutonomyLevelDto,
    ShellRedirectPolicyDto,
    NetworkAccessDto,
    SecuritySettingsDto,
    ProxySettingsDto,
    MemorySettingsDto,
    WebSearchSettingsDto,
    BrowserSettingsDto,
    DelegateAgentDto,
    SettingsDto,
    GetSettingsResponse,
    SecuritySettingsPatchDto,
    ProxySettingsPatchDto,
    MemorySettingsPatchDto,
    WebSearchSettingsPatchDto,
    BrowserSettingsPatchDto,
    SettingsPatchDto,
    DelegateAgentsResponse,
    PatchDelegateAgentsRequest,
    PatchDelegateAgentDto,
};

#[cfg(test)]
mod settings_tests;

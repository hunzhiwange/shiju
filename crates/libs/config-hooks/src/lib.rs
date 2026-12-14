use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct HooksConfig {
    #[serde(default = "default_hooks_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub builtin: BuiltinHooksConfig,
    #[serde(default)]
    pub plugins: PluginHooksConfig,
    #[serde(default)]
    pub required: Vec<String>,
}

impl Default for HooksConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            builtin: BuiltinHooksConfig::default(),
            plugins: PluginHooksConfig::default(),
            required: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct BuiltinHooksConfig {
    pub command_logger: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PluginHooksConfig {
    pub enabled: bool,
}

impl Default for PluginHooksConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

fn default_hooks_enabled() -> bool {
    true
}
#[cfg(test)]
#[path = "hooks_tests.rs"]
mod hooks_tests;

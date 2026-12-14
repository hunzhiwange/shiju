use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum CompatibleApiMode {
    OpenAiChatCompletions,
    OpenAiResponses,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderApiMode {
    OpenAiChatCompletions,
    OpenAiResponses,
}

impl ProviderApiMode {
    pub fn as_compatible_mode(self) -> CompatibleApiMode {
        match self {
            Self::OpenAiChatCompletions => CompatibleApiMode::OpenAiChatCompletions,
            Self::OpenAiResponses => CompatibleApiMode::OpenAiResponses,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
pub struct ModelProviderConfig {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub wire_api: Option<String>,
    #[serde(default)]
    pub requires_openai_auth: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
pub struct ProviderConfig {
    #[serde(default)]
    pub reasoning_level: Option<String>,
}
#[cfg(test)]
#[path = "provider_tests.rs"]
mod provider_tests;

pub fn is_moonshot_alias(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "moonshot" | "moonshot-intl" | "kimi" | "kimi-k2" | "kimi-k2-5"
    )
}

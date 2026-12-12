use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DingTalkConfig {
    pub client_id: String,
    pub client_secret: String,
    #[serde(default)]
    pub allowed_users: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DingTalkInstanceConfig {
    pub id: String,
    #[serde(flatten)]
    pub config: DingTalkConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum QQReceiveMode {
    Websocket,
    #[default]
    Webhook,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct QQConfig {
    pub app_id: String,
    pub app_secret: String,
    #[serde(default)]
    pub allowed_users: Vec<String>,
    #[serde(default)]
    pub receive_mode: QQReceiveMode,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct QQInstanceConfig {
    pub id: String,
    #[serde(flatten)]
    pub config: QQConfig,
}

#[cfg(test)]
#[path = "other_tests.rs"]
mod other_tests;

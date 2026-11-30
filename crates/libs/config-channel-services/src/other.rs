//! 钉钉和 QQ 的连接配置。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// DingTalk 通道配置。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DingTalkConfig {
    pub client_id: String,
    pub client_secret: String,
    #[serde(default)]
    pub allowed_users: Vec<String>,
}

/// 命名 DingTalk 通道实例配置。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DingTalkInstanceConfig {
    /// 稳定实例 ID，用于员工绑定和 profile ref。
    pub id: String,
    /// DingTalk 通道原有配置字段。
    #[serde(flatten)]
    pub config: DingTalkConfig,
}

/// QQ 接收模式。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum QQReceiveMode {
    /// 通过 WebSocket 接收消息。
    Websocket,
    /// 通过 Webhook 接收消息。
    #[default]
    Webhook,
}

/// QQ 通道配置。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct QQConfig {
    pub app_id: String,
    pub app_secret: String,
    #[serde(default)]
    pub allowed_users: Vec<String>,
    #[serde(default)]
    pub receive_mode: QQReceiveMode,
}

/// 命名 QQ 通道实例。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct QQInstanceConfig {
    pub id: String,
    #[serde(flatten)]
    pub config: QQConfig,
}

#[cfg(test)]
#[path = "other_tests.rs"]
mod other_tests;

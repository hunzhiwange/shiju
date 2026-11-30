//! 通用群聊回复与 Webhook 配置。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 群聊回复模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GroupReplyMode {
    /// 仅在被提及时回复。
    MentionOnly,
    /// 对所有消息都进行回复判定。
    AllMessages,
}

impl GroupReplyMode {
    #[must_use]
    pub fn requires_mention(self) -> bool {
        matches!(self, Self::MentionOnly)
    }
}

/// 群聊回复细粒度配置。
///
/// 用于统一表达“是否需要提及”和“允许哪些发送者触发”这两个条件。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct GroupReplyConfig {
    /// 显式配置的群聊回复模式。
    #[serde(default)]
    pub mode: Option<GroupReplyMode>,

    /// 允许触发群聊回复的发送者 ID 列表。
    #[serde(default)]
    pub allowed_sender_ids: Vec<String>,
}

/// 解析最终生效的群聊回复模式。
///
/// 优先使用 `group_reply.mode`，若缺失则回退到旧字段 `mention_only`，最后使用
/// 传入的默认值。
pub fn resolve_group_reply_mode(
    group_reply: Option<&GroupReplyConfig>,
    legacy_mention_only: Option<bool>,
    default_mode: GroupReplyMode,
) -> GroupReplyMode {
    if let Some(mode) = group_reply.and_then(|cfg| cfg.mode) {
        return mode;
    }
    if let Some(mention_only) = legacy_mention_only {
        return if mention_only {
            GroupReplyMode::MentionOnly
        } else {
            GroupReplyMode::AllMessages
        };
    }
    default_mode
}

/// 克隆群聊回复允许的发送者列表。
pub fn clone_group_reply_allowed_sender_ids(group_reply: Option<&GroupReplyConfig>) -> Vec<String> {
    group_reply.map(|cfg| cfg.allowed_sender_ids.clone()).unwrap_or_default()
}

/// Webhook 通道配置。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WebhookConfig {
    /// Webhook 监听端口。
    pub port: u16,
    /// 用于签名校验的可选密钥。
    pub secret: Option<String>,
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;

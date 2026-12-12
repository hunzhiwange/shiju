use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GroupReplyMode {
    MentionOnly,
    AllMessages,
}

impl GroupReplyMode {
    #[must_use]
    pub fn requires_mention(self) -> bool {
        matches!(self, Self::MentionOnly)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct GroupReplyConfig {
    #[serde(default)]
    pub mode: Option<GroupReplyMode>,

    #[serde(default)]
    pub allowed_sender_ids: Vec<String>,
}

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

pub fn clone_group_reply_allowed_sender_ids(group_reply: Option<&GroupReplyConfig>) -> Vec<String> {
    group_reply.map(|cfg| cfg.allowed_sender_ids.clone()).unwrap_or_default()
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WebhookConfig {
    pub port: u16,
    pub secret: Option<String>,
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;

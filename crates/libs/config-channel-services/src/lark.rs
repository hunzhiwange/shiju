use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use config_channel_types::{
    GroupReplyConfig, GroupReplyMode, clone_group_reply_allowed_sender_ids,
    resolve_group_reply_mode,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum LarkReceiveMode {
    #[default]
    Websocket,
    Webhook,
}

pub fn default_lark_draft_update_interval_ms() -> u64 {
    3000
}

pub fn default_lark_max_draft_edits() -> u32 {
    20
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FeishuConfig {
    pub app_id: String,
    pub app_secret: String,
    #[serde(default)]
    pub encrypt_key: Option<String>,
    #[serde(default)]
    pub verification_token: Option<String>,
    #[serde(default)]
    pub allowed_users: Vec<String>,
    #[serde(default)]
    pub group_reply: Option<GroupReplyConfig>,
    #[serde(default)]
    pub receive_mode: LarkReceiveMode,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default = "default_lark_draft_update_interval_ms")]
    pub draft_update_interval_ms: u64,
    #[serde(default = "default_lark_max_draft_edits")]
    pub max_draft_edits: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FeishuInstanceConfig {
    pub id: String,
    #[serde(flatten)]
    pub config: FeishuConfig,
}

impl FeishuConfig {
    #[must_use]
    pub fn has_required_credentials(&self) -> bool {
        !self.app_id.trim().is_empty() && !self.app_secret.trim().is_empty()
    }

    #[must_use]
    pub fn effective_group_reply_mode(&self) -> GroupReplyMode {
        resolve_group_reply_mode(self.group_reply.as_ref(), None, GroupReplyMode::AllMessages)
    }

    #[must_use]
    pub fn group_reply_allowed_sender_ids(&self) -> Vec<String> {
        clone_group_reply_allowed_sender_ids(self.group_reply.as_ref())
    }
}
#[cfg(test)]
#[path = "lark_tests.rs"]
mod lark_tests;

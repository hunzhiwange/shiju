use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, JsonSchema)]
pub struct WeComConfig {
    pub bot_id: String,
    pub secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WeComInstanceConfig {
    pub id: String,
    #[serde(flatten)]
    pub config: WeComConfig,
}

impl WeComConfig {
    pub const CRON_INSTANCE: &'static str = "cron-notifications";

    pub fn is_cron_instance(id: &str) -> bool {
        id == Self::CRON_INSTANCE
            || id
                .strip_prefix(Self::CRON_INSTANCE)
                .and_then(|suffix| suffix.strip_prefix('-'))
                .is_some_and(|suffix| {
                    suffix.len() == 32 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
    }

    pub fn has_required_credentials(&self) -> bool {
        !self.bot_id.trim().is_empty() && !self.secret.trim().is_empty()
    }
}

impl std::fmt::Debug for WeComConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WeComConfig")
            .field("bot_id", &self.bot_id)
            .field("secret", &"[REDACTED]")
            .finish()
    }
}

#[derive(Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WeComWebhookConfig {
    pub webhook_url: String,
}

impl std::fmt::Debug for WeComWebhookConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WeComWebhookConfig").field("webhook_url", &"[REDACTED]").finish()
    }
}

#[cfg(test)]
#[path = "wecom_tests.rs"]
mod tests;

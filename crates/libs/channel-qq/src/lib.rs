use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::RwLock;

mod auth;
mod channel_impl;
mod content;
mod gateway;
mod outbound;
mod webhook;

#[cfg(test)]
use self::content::{
    build_media_message_body, build_text_message_body, compose_message_content,
    parse_outgoing_content,
};
#[cfg(test)]
use channel_types::Channel;

const QQ_API_BASE: &str = "https://api.sgroup.qq.com";

const QQ_AUTH_URL: &str = "https://bots.qq.com/app/getAppAccessToken";

const DEDUP_CAPACITY: usize = 10_000;

pub struct QQChannel {
    app_id: String,
    app_secret: String,
    allowed_users: Vec<String>,
    token_cache: Arc<RwLock<Option<(String, u64)>>>,
    dedup: Arc<RwLock<HashSet<String>>>,
    #[cfg(test)]
    auth_url_override: Option<String>,
    #[cfg(test)]
    api_base_override: Option<String>,
    #[cfg(any(test, feature = "test-support"))]
    outbound_recorder: Option<Arc<tokio::sync::Mutex<Vec<channel_types::SendMessage>>>>,
}

impl QQChannel {
    pub fn new(app_id: String, app_secret: String, allowed_users: Vec<String>) -> Self {
        Self {
            app_id,
            app_secret,
            allowed_users,
            token_cache: Arc::new(RwLock::new(None)),
            dedup: Arc::new(RwLock::new(HashSet::new())),
            #[cfg(test)]
            auth_url_override: None,
            #[cfg(test)]
            api_base_override: None,
            #[cfg(any(test, feature = "test-support"))]
            outbound_recorder: None,
        }
    }

    fn http_client(&self) -> reqwest::Client {
        channel_support::http::proxied_client("channel.qq")
    }

    fn auth_url(&self) -> &str {
        #[cfg(test)]
        if let Some(auth_url) = self.auth_url_override.as_deref() {
            return auth_url;
        }

        QQ_AUTH_URL
    }

    fn api_base(&self) -> &str {
        #[cfg(test)]
        if let Some(api_base) = self.api_base_override.as_deref() {
            return api_base;
        }

        QQ_API_BASE
    }

    #[cfg(test)]
    fn with_auth_url(mut self, auth_url: String) -> Self {
        self.auth_url_override = Some(auth_url.trim_end_matches('/').to_string());
        self
    }

    #[cfg(test)]
    fn with_api_base(mut self, api_base: String) -> Self {
        self.api_base_override = Some(api_base.trim_end_matches('/').to_string());
        self
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn with_outbound_recorder(
        mut self,
        recorder: Arc<tokio::sync::Mutex<Vec<channel_types::SendMessage>>>,
    ) -> Self {
        self.outbound_recorder = Some(recorder);
        self
    }

    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    fn is_user_allowed(&self, user_id: &str) -> bool {
        self.allowed_users.iter().any(|u| u == "*" || u == user_id)
    }

    async fn is_duplicate(&self, msg_id: &str) -> bool {
        if msg_id.is_empty() {
            return false;
        }

        let mut dedup = self.dedup.write().await;

        if dedup.contains(msg_id) {
            return true;
        }

        if dedup.len() >= DEDUP_CAPACITY {
            let to_remove: Vec<String> = dedup.iter().take(DEDUP_CAPACITY / 2).cloned().collect();
            for key in to_remove {
                dedup.remove(&key);
            }
        }

        dedup.insert(msg_id.to_string());
        false
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(any(test, feature = "test-support"))]
impl QQChannel {
    pub async fn command_flow_websocket_frame(
        &self,
        frame: &serde_json::Value,
    ) -> Option<channel_types::ChannelMessage> {
        if frame.get("op").and_then(serde_json::Value::as_u64) != Some(0) {
            return None;
        }
        self.parse_dispatch_message_event(frame.get("t")?.as_str()?, frame.get("d")?).await
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod host_migration_42_tests;

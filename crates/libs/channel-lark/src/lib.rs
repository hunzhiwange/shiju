mod ack;
mod constants;
mod formatting;
mod parsing;
mod token;
mod types;
mod webhook;
mod ws;

use channel_types::{Channel, SendMessage};
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::{Arc, RwLock as StdRwLock};
use token::CachedTenantToken;
use tokio::sync::RwLock;

#[allow(unused_imports)]
pub(crate) use ack::{
    LarkAckLocale, detect_lark_ack_locale, map_locale_tag, random_lark_ack_reaction,
};

#[allow(unused_imports)]
pub(crate) use constants::{
    FEISHU_BASE_URL, FEISHU_WS_BASE_URL, LARK_ACK_REACTIONS_EN, LARK_ACK_REACTIONS_JA,
    LARK_ACK_REACTIONS_ZH_CN, LARK_ACK_REACTIONS_ZH_TW, LARK_DEFAULT_TOKEN_TTL,
    LARK_IMAGE_DOWNLOAD_FALLBACK_TEXT, LARK_INVALID_ACCESS_TOKEN_CODE,
};

#[allow(unused_imports)]
pub(crate) use parsing::{normalize_group_reply_allowed_sender_ids, should_respond_in_group};

#[allow(unused_imports)]
pub(crate) use token::{ensure_lark_send_success, should_refresh_lark_tenant_token};
#[cfg(test)]
pub(crate) use token::{extract_lark_token_ttl_seconds, next_token_refresh_deadline};

#[allow(unused_imports)]
pub(crate) use tokio_tungstenite::tungstenite::Message as WsMsg;

#[allow(unused_imports)]
pub(crate) use ws::should_refresh_last_recv;

pub(crate) type ChannelMessage = channel_types::ChannelMessage;

#[derive(Clone)]
pub struct LarkChannel {
    app_id: String,
    app_secret: String,
    verification_token: String,
    port: Option<u16>,
    allowed_users: Vec<String>,
    group_reply_allowed_sender_ids: Vec<String>,
    resolved_bot_open_id: Arc<StdRwLock<Option<String>>>,
    mention_only: bool,
    #[cfg(test)]
    api_base_override: Option<String>,
    receive_mode: config_channel_services::LarkReceiveMode,
    tenant_token: Arc<RwLock<Option<CachedTenantToken>>>,
    ws_seen_ids: Arc<RwLock<HashMap<String, std::time::Instant>>>,
}

impl LarkChannel {

    fn new(
        app_id: String,
        app_secret: String,
        verification_token: String,
        port: Option<u16>,
        allowed_users: Vec<String>,
        mention_only: bool,
    ) -> Self {
        Self {
            app_id,
            app_secret,
            verification_token,
            port,
            allowed_users,
            group_reply_allowed_sender_ids: Vec::new(),
            resolved_bot_open_id: Arc::new(StdRwLock::new(None)),
            mention_only,
            #[cfg(test)]
            api_base_override: None,
            receive_mode: config_channel_services::LarkReceiveMode::default(),
            tenant_token: Arc::new(RwLock::new(None)),
            ws_seen_ids: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn from_feishu_config(config: &config_channel_services::FeishuConfig) -> Self {
        let mut ch = Self::new(
            config.app_id.clone(),
            config.app_secret.clone(),
            config.verification_token.clone().unwrap_or_default(),
            config.port,
            config.allowed_users.clone(),
            config.effective_group_reply_mode().requires_mention(),
        );
        ch.group_reply_allowed_sender_ids =
            normalize_group_reply_allowed_sender_ids(config.group_reply_allowed_sender_ids());
        ch.receive_mode = config.receive_mode.clone();
        ch
    }

    fn http_client(&self) -> reqwest::Client {
        channel_support::http::proxied_client("channel.feishu")
    }

    fn channel_name(&self) -> &'static str {
        "feishu"
    }

    fn api_base(&self) -> &str {
        #[cfg(test)]
        if let Some(api_base) = self.api_base_override.as_deref() {
            return api_base;
        }

        FEISHU_BASE_URL
    }

    #[cfg(test)]
    fn with_api_base(mut self, api_base: String) -> Self {
        self.api_base_override = Some(api_base.trim_end_matches('/').to_string());
        self
    }

    fn ws_base(&self) -> &'static str {
        FEISHU_WS_BASE_URL
    }

    fn tenant_access_token_url(&self) -> String {
        format!("{}/auth/v3/tenant_access_token/internal", self.api_base())
    }

    fn bot_info_url(&self) -> String {
        format!("{}/bot/v3/info", self.api_base())
    }

    fn send_message_url(&self) -> String {
        format!("{}/im/v1/messages?receive_id_type=chat_id", self.api_base())
    }

    fn message_reaction_url(&self, message_id: &str) -> String {
        format!("{}/im/v1/messages/{message_id}/reactions", self.api_base())
    }

    fn image_download_url(&self, image_key: &str) -> String {
        format!("{}/im/v1/images/{image_key}", self.api_base())
    }

    fn is_user_allowed(&self, open_id: &str) -> bool {
        self.allowed_users.iter().any(|u| u == "*" || u == open_id)
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Channel for LarkChannel {
    fn name(&self) -> &str {
        self.channel_name()
    }

    async fn send(&self, message: &SendMessage) -> anyhow::Result<()> {
        use channel_support::outbound_delivery::{ChannelDeliveryError, DeliveryFailureKind};
        let bodies = formatting::prepare_lark_message_bodies(&message.content, &message.recipient)
            .map_err(|_| ChannelDeliveryError {
                confirmed_parts: 0,
                total_parts: 0,
                failed_part_index: 0,
                kind: DeliveryFailureKind::NotSent,
            })?;
        if bodies.is_empty() {
            return Ok(());
        }
        let error = |index, kind| ChannelDeliveryError {
            confirmed_parts: index,
            total_parts: bodies.len(),
            failed_part_index: index,
            kind,
        };
        let token_timeout = std::time::Duration::from_secs(30);
        let mut token = tokio::time::timeout(token_timeout, self.get_tenant_access_token())
            .await
            .map_err(|_| error(0, DeliveryFailureKind::NotSent))?
            .map_err(|_| error(0, DeliveryFailureKind::NotSent))?;
        let url = self.send_message_url();
        for (index, body) in bodies.iter().enumerate() {
            let mut retried = false;
            loop {
                let (status, response) = self
                    .send_text_once(&url, &token, body)
                    .await
                    .map_err(|_| error(index, DeliveryFailureKind::Unknown))?;
                if !status.is_server_error()
                    && !retried
                    && should_refresh_lark_tenant_token(status, &response)
                {
                    self.invalidate_token().await;
                    token = tokio::time::timeout(token_timeout, self.get_tenant_access_token())
                        .await
                        .map_err(|_| error(index, DeliveryFailureKind::Rejected))?
                        .map_err(|_| error(index, DeliveryFailureKind::Rejected))?;
                    retried = true;
                    continue;
                }
                if ensure_lark_send_success(status, &response, "message delivery").is_err() {
                    let kind = if status.is_client_error()
                        || (status.is_success()
                            && token::extract_lark_response_code(&response)
                                .is_some_and(|code| code != 0))
                    {
                        DeliveryFailureKind::Rejected
                    } else {
                        DeliveryFailureKind::Unknown
                    };
                    return Err(error(index, kind).into());
                }
                break;
            }
        }
        Ok(())
    }

    async fn listen(&self, tx: tokio::sync::mpsc::Sender<ChannelMessage>) -> anyhow::Result<()> {
        use config_channel_services::LarkReceiveMode;
        match self.receive_mode {
            LarkReceiveMode::Websocket => self.listen_ws(tx).await,
            LarkReceiveMode::Webhook => self.listen_http(tx).await,
        }
    }

    async fn health_check(&self) -> bool {
        self.get_tenant_access_token().await.is_ok()
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
mod formatting_tests;

#[cfg(test)]
mod test_support;

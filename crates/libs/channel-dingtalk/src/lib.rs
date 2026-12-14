#![cfg(not(target_arch = "wasm32"))]

use channel_types::{Channel, ChannelMessage, SendMessage};
use async_trait::async_trait;
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

mod outbound;

const DINGTALK_BOT_CALLBACK_TOPIC: &str = "/v1.0/im/bot/messages/get";
const DINGTALK_GATEWAY_CONNECTIONS_OPEN_URL: &str =
    "https://api.dingtalk.com/v1.0/gateway/connections/open";

pub struct DingTalkChannel {
    client_id: String,
    client_secret: String,
    allowed_users: Vec<String>,
    session_webhooks: Arc<RwLock<HashMap<String, String>>>,
    #[cfg(test)]
    gateway_endpoint: String,
}

#[derive(serde::Deserialize)]
struct GatewayResponse {
    endpoint: String,
    ticket: String,
}

impl DingTalkChannel {
    pub fn new(client_id: String, client_secret: String, allowed_users: Vec<String>) -> Self {
        Self {
            client_id,
            client_secret,
            allowed_users,
            session_webhooks: Arc::new(RwLock::new(HashMap::new())),
            #[cfg(test)]
            gateway_endpoint: DINGTALK_GATEWAY_CONNECTIONS_OPEN_URL.to_string(),
        }
    }

    #[cfg(test)]
    fn with_gateway_endpoint_for_test(mut self, endpoint: String) -> Self {
        self.gateway_endpoint = endpoint;
        self
    }

    fn gateway_endpoint(&self) -> &str {
        #[cfg(test)]
        {
            &self.gateway_endpoint
        }
        #[cfg(not(test))]
        {
            DINGTALK_GATEWAY_CONNECTIONS_OPEN_URL
        }
    }

    fn http_client(&self) -> reqwest::Client {
        channel_support::http::proxied_client("channel.dingtalk")
    }

    fn is_user_allowed(&self, user_id: &str) -> bool {
        self.allowed_users.iter().any(|u| u == "*" || u == user_id)
    }

    fn gateway_registration_body(&self) -> serde_json::Value {
        serde_json::json!({
            "clientId": self.client_id,
            "clientSecret": self.client_secret,
            "subscriptions": [
                {
                    "type": "CALLBACK",
                    "topic": DINGTALK_BOT_CALLBACK_TOPIC,
                }
            ],
        })
    }

    fn websocket_url(gw: &GatewayResponse) -> String {
        format!("{}?ticket={}", gw.endpoint, gw.ticket)
    }

    fn frame_message_id(frame: &serde_json::Value) -> &str {
        frame.get("headers").and_then(|h| h.get("messageId")).and_then(|m| m.as_str()).unwrap_or("")
    }

    fn stream_response_frame(message_id: &str) -> serde_json::Value {
        serde_json::json!({
            "code": 200,
            "headers": {
                "contentType": "application/json",
                "messageId": message_id,
            },
            "message": "OK",
            "data": "",
        })
    }

    fn channel_message_from_data(&self, data: &serde_json::Value) -> Option<ChannelMessage> {
        let content = data
            .get("text")
            .and_then(|t| t.get("content"))
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .trim();

        if content.is_empty() {
            return None;
        }

        let sender_id = data.get("senderStaffId").and_then(|s| s.as_str()).unwrap_or("unknown");

        if !self.is_user_allowed(sender_id) {
            tracing::warn!("钉钉：忽略未授权用户的消息: {sender_id}");
            return None;
        }

        let chat_id = Self::resolve_chat_id(data, sender_id);

        Some(ChannelMessage {
            instance_id: "default".to_string(),
            id: Uuid::new_v4().to_string(),
            sender: sender_id.to_string(),
            reply_target: chat_id,
            content: content.to_string(),
            channel: "dingtalk".to_string(),
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            thread_ts: None,
        })
    }

    async fn cache_session_webhook(
        &self,
        chat_id: &str,
        sender_id: &str,
        data: &serde_json::Value,
    ) {
        if let Some(webhook) = data.get("sessionWebhook").and_then(|w| w.as_str()) {
            let webhook = webhook.to_string();
            let mut webhooks = self.session_webhooks.write().await;
            webhooks.insert(chat_id.to_string(), webhook.clone());
            webhooks.insert(sender_id.to_string(), webhook);
        }
    }

    fn parse_stream_data(frame: &serde_json::Value) -> Option<serde_json::Value> {
        match frame.get("data") {
            Some(serde_json::Value::String(raw)) => serde_json::from_str(raw).ok(),
            Some(serde_json::Value::Object(_)) => frame.get("data").cloned(),
            _ => None,
        }
    }

    fn resolve_chat_id(data: &serde_json::Value, sender_id: &str) -> String {
        let is_private_chat = data
            .get("conversationType")
            .and_then(|value| {
                value.as_str().map(|v| v == "1").or_else(|| value.as_i64().map(|v| v == 1))
            })
            .unwrap_or(true);

        if is_private_chat {
            sender_id.to_string()
        } else {
            data.get("conversationId").and_then(|c| c.as_str()).unwrap_or(sender_id).to_string()
        }
    }

    async fn register_connection(&self) -> anyhow::Result<GatewayResponse> {
        let body = self.gateway_registration_body();

        let resp = self.http_client().post(self.gateway_endpoint()).json(&body).send().await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err = resp.text().await.unwrap_or_default();
            let sanitized = agent_providers::sanitize_api_error(&err);
            anyhow::bail!("钉钉网关注册失败 ({status}): {sanitized}");
        }

        let gw: GatewayResponse = resp.json().await?;
        Ok(gw)
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Channel for DingTalkChannel {
    fn name(&self) -> &str {
        "dingtalk"
    }

    async fn send(&self, message: &SendMessage) -> anyhow::Result<()> {
        self.send_webhook_reply(message).await
    }

    async fn listen(&self, tx: tokio::sync::mpsc::Sender<ChannelMessage>) -> anyhow::Result<()> {
        tracing::info!("钉钉：正在注册网关连接...");

        let gw = self.register_connection().await?;
        let ws_url = Self::websocket_url(&gw);

        tracing::info!("钉钉：正在连接到 Stream WebSocket...");
        let (ws_stream, _) = tokio_tungstenite::connect_async(&ws_url).await?;
        let (mut write, mut read) = ws_stream.split();

        tracing::info!("钉钉：已连接，正在监听消息...");

        while let Some(msg) = read.next().await {
            let msg = match msg {
                Ok(Message::Text(t)) => t,
                Ok(Message::Close(_)) => break,
                Err(e) => {
                    let sanitized =
                        agent_providers::sanitize_api_error(&e.to_string());
                    tracing::warn!("钉钉 WebSocket 错误: {sanitized}");
                    break;
                }
                _ => continue,
            };

            let frame: serde_json::Value = match serde_json::from_str(msg.as_ref()) {
                Ok(v) => v,
                Err(_) => continue,
            };

            let frame_type = frame.get("type").and_then(|t| t.as_str()).unwrap_or("");

            match frame_type {
                "SYSTEM" => {
                    let pong = Self::stream_response_frame(Self::frame_message_id(&frame));

                    if let Err(e) = write.send(Message::Text(pong.to_string().into())).await {
                        tracing::warn!("钉钉：发送 pong 失败: {e}");
                        break;
                    }
                }
                "EVENT" | "CALLBACK" => {
                    let data = match Self::parse_stream_data(&frame) {
                        Some(v) => v,
                        None => {
                            tracing::debug!("钉钉：帧无可解析的数据载荷");
                            continue;
                        }
                    };

                    let channel_msg = match self.channel_message_from_data(&data) {
                        Some(message) => message,
                        None => continue,
                    };
                    let sender_id = channel_msg.sender.clone();
                    let chat_id = channel_msg.reply_target.clone();

                    self.cache_session_webhook(&chat_id, &sender_id, &data).await;

                    let ack = Self::stream_response_frame(Self::frame_message_id(&frame));
                    let _ = write.send(Message::Text(ack.to_string().into())).await;

                    if tx.send(channel_msg).await.is_err() {
                        tracing::warn!("钉钉：消息通道已关闭");
                        break;
                    }
                }
                _ => {}
            }
        }

        anyhow::bail!("钉钉 WebSocket 流已结束")
    }

    async fn health_check(&self) -> bool {
        self.register_connection().await.is_ok()
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
mod outbound_tests;

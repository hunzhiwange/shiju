//! 飞书通道的 WebSocket、Webhook 和出站投递。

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

/// 重导出 Lark 确认相关类型和函数
#[allow(unused_imports)]
pub(crate) use ack::{
    LarkAckLocale, detect_lark_ack_locale, map_locale_tag, random_lark_ack_reaction,
};

/// 重导出平台常量
#[allow(unused_imports)]
pub(crate) use constants::{
    FEISHU_BASE_URL, FEISHU_WS_BASE_URL, LARK_ACK_REACTIONS_EN, LARK_ACK_REACTIONS_JA,
    LARK_ACK_REACTIONS_ZH_CN, LARK_ACK_REACTIONS_ZH_TW, LARK_DEFAULT_TOKEN_TTL,
    LARK_IMAGE_DOWNLOAD_FALLBACK_TEXT, LARK_INVALID_ACCESS_TOKEN_CODE,
};

/// 重导出消息解析函数
#[allow(unused_imports)]
pub(crate) use parsing::{normalize_group_reply_allowed_sender_ids, should_respond_in_group};

/// 重导出令牌管理函数
#[allow(unused_imports)]
pub(crate) use token::{ensure_lark_send_success, should_refresh_lark_tenant_token};
#[cfg(test)]
pub(crate) use token::{extract_lark_token_ttl_seconds, next_token_refresh_deadline};

/// 重导出 WebSocket 消息类型
#[allow(unused_imports)]
pub(crate) use tokio_tungstenite::tungstenite::Message as WsMsg;

/// 重导出 WebSocket 接收时间刷新判断函数
#[allow(unused_imports)]
pub(crate) use ws::should_refresh_last_recv;

/// 通道消息类型别名
pub(crate) type ChannelMessage = channel_types::ChannelMessage;

/// 飞书通道实现
///
/// 该结构体实现了 `Channel` trait，提供与 Lark 和飞书平台的完整集成能力。
/// 支持两种事件接收模式，通过配置中的 `receive_mode` 参数进行选择：
///
/// - **`websocket`**（默认）：使用持久化 WebSocket 长连接接收事件，无需公网 URL
/// - **`webhook`**：启动 HTTP 回调服务器接收事件，需要公网可访问的 HTTPS 端点
///
#[derive(Clone)]
pub struct LarkChannel {
    /// 飞书应用的 App ID
    app_id: String,
    /// 飞书应用的 App Secret
    app_secret: String,
    /// 用于验证 Webhook 请求的令牌
    verification_token: String,
    /// Webhook 模式下监听的端口号
    port: Option<u16>,
    /// 允许与机器人交互的用户 open_id 白名单
    allowed_users: Vec<String>,
    /// 在群聊中允许触发回复的发送者 ID 列表
    group_reply_allowed_sender_ids: Vec<String>,
    /// 运行时通过 `/bot/v3/info` 接口解析的机器人 open_id
    resolved_bot_open_id: Arc<StdRwLock<Option<String>>>,
    /// 是否仅在@机器人时才响应群聊消息
    mention_only: bool,
    /// 平台类型（Lark 或飞书）
    #[cfg(test)]
    api_base_override: Option<String>,
    /// 事件接收模式：WebSocket 长连接或 HTTP Webhook
    receive_mode: config_channel_services::LarkReceiveMode,
    /// 缓存的租户访问令牌
    tenant_token: Arc<RwLock<Option<CachedTenantToken>>>,
    /// 消息去重集合：记录 WebSocket 消息 ID 及其首次见到的时间
    /// 用于防止消息重复分发，保留最近约 30 分钟的数据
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

    /// 从 FeishuConfig 创建飞书专用通道
    ///
    /// 强制使用飞书（国内版）平台。
    ///
    /// # 参数
    ///
    /// * `config` - 飞书配置对象
    ///
    /// # 返回值
    ///
    /// 返回配置为飞书平台的通道实例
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

    /// 获取 HTTP 客户端
    ///
    /// 创建配置了平台代理设置的 HTTP 客户端实例。
    fn http_client(&self) -> reqwest::Client {
        // 令牌获取和媒体下载也必须有期限，不能在模型执行超时之外永久占用聊天。
        channel_support::http::proxied_client("channel.feishu")
    }

    /// 获取通道名称
    ///
    /// 返回飞书通道名称。
    fn channel_name(&self) -> &'static str {
        "feishu"
    }

    /// 获取 API 基础 URL
    ///
    /// 根据平台类型返回对应的 Open API 基础地址。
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

    /// 获取 WebSocket 基础 URL
    ///
    /// 根据平台类型返回对应的 WebSocket 服务地址。
    fn ws_base(&self) -> &'static str {
        FEISHU_WS_BASE_URL
    }

    /// 获取租户访问令牌的 API URL
    ///
    /// 构造用于获取 tenant_access_token 的完整 URL。
    fn tenant_access_token_url(&self) -> String {
        format!("{}/auth/v3/tenant_access_token/internal", self.api_base())
    }

    /// 获取机器人信息的 API URL
    ///
    /// 构造用于获取机器人信息的完整 URL（`/bot/v3/info`）。
    fn bot_info_url(&self) -> String {
        format!("{}/bot/v3/info", self.api_base())
    }

    /// 获取发送消息的 API URL
    ///
    /// 构造发送消息的完整 URL，使用 `chat_id` 作为接收者 ID 类型。
    fn send_message_url(&self) -> String {
        format!("{}/im/v1/messages?receive_id_type=chat_id", self.api_base())
    }

    /// 获取消息反应的 API URL
    ///
    /// 构造指定消息的反应操作 URL。
    ///
    /// # 参数
    ///
    /// * `message_id` - 消息 ID
    fn message_reaction_url(&self, message_id: &str) -> String {
        format!("{}/im/v1/messages/{message_id}/reactions", self.api_base())
    }

    /// 获取图片下载的 API URL
    ///
    /// 构造下载指定图片的完整 URL。
    ///
    /// # 参数
    ///
    /// * `image_key` - 图片的唯一标识符
    fn image_download_url(&self, image_key: &str) -> String {
        format!("{}/im/v1/images/{image_key}", self.api_base())
    }

    /// 检查用户是否在白名单中
    ///
    /// 验证指定的用户 open_id 是否被允许与机器人交互。
    /// 如果白名单包含 `"*"`，则所有用户都被允许。
    ///
    /// # 参数
    ///
    /// * `open_id` - 用户的 open_id
    ///
    /// # 返回值
    ///
    /// 如果用户被允许返回 `true`，否则返回 `false`
    fn is_user_allowed(&self, open_id: &str) -> bool {
        self.allowed_users.iter().any(|u| u == "*" || u == open_id)
    }
}

/// 为 LarkChannel 实现 Channel trait
#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Channel for LarkChannel {
    /// 获取通道名称
    ///
    /// 返回飞书通道的稳定标识。
    fn name(&self) -> &str {
        self.channel_name()
    }

    /// 发送消息到 Lark/飞书
    ///
    /// 将文本消息发送给指定的接收者。该方法会自动处理令牌过期和重试逻辑：
    ///
    /// 1. 获取当前的 tenant_access_token
    /// 2. 发送消息
    /// 3. 如果返回令牌无效错误，刷新令牌后重试一次
    /// 4. 如果重试仍失败，返回错误
    ///
    /// # 参数
    ///
    /// * `message` - 要发送的消息，包含接收者 ID 和消息内容
    ///
    /// # 返回值
    ///
    /// 成功返回 `Ok(())`，失败返回错误信息
    ///
    /// # 错误
    ///
    /// - 如果获取令牌失败
    /// - 如果发送请求失败
    /// - 如果令牌刷新后仍然发送失败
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
                // Server errors are ambiguous even if their body mentions a token.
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

    /// 启动事件监听
    ///
    /// 根据配置的接收模式启动对应的事件监听器：
    ///
    /// - **WebSocket 模式**：建立持久化 WebSocket 连接，实时接收推送事件
    /// - **Webhook 模式**：启动 HTTP 服务器，监听平台推送的回调请求
    ///
    /// # 参数
    ///
    /// * `tx` - 用于发送接收到的消息的通道发送端
    ///
    /// # 返回值
    ///
    /// 成功返回 `Ok(())`，监听过程中出错返回错误
    async fn listen(&self, tx: tokio::sync::mpsc::Sender<ChannelMessage>) -> anyhow::Result<()> {
        use config_channel_services::LarkReceiveMode;
        match self.receive_mode {
            LarkReceiveMode::Websocket => self.listen_ws(tx).await,
            LarkReceiveMode::Webhook => self.listen_http(tx).await,
        }
    }

    /// 执行健康检查
    ///
    /// 通过尝试获取租户访问令牌来验证通道配置是否正确。
    /// 如果能成功获取令牌，说明配置有效。
    ///
    /// # 返回值
    ///
    /// 配置有效返回 `true`，否则返回 `false`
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

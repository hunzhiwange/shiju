use config_channel_types::WebhookConfig;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::PathBuf;

#[cfg(not(target_arch = "wasm32"))]
use config_channel_services::email::EmailConfig;
use config_channel_services::lark::{FeishuConfig, FeishuInstanceConfig};
use config_channel_services::wechat::WeChatConfig;
use config_channel_services::wecom::{WeComConfig, WeComWebhookConfig};
use config_channel_services::other::{DingTalkConfig, DingTalkInstanceConfig, QQConfig};

/// 默认的单条通道消息处理超时时间，单位为秒。
pub fn default_channel_message_timeout_secs() -> u64 {
    300
}

pub const DEFAULT_CHANNEL_INSTANCE_ID: &str = "default";

/// 已解析的通道实例 profile ref。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelInstanceProfile {
    pub channel_type: &'static str,
    pub instance_id: String,
    pub profile_ref: String,
}

/// 通道实例 profile ref 解析错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelInstanceProfileError {
    channel_type: &'static str,
    instance_id: String,
    reason: ChannelInstanceProfileErrorReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ChannelInstanceProfileErrorReason {
    Empty,
    Unsafe,
    Duplicate,
}

impl ChannelInstanceProfileError {
    fn empty_id(channel_type: &'static str) -> Self {
        Self {
            channel_type,
            instance_id: String::new(),
            reason: ChannelInstanceProfileErrorReason::Empty,
        }
    }

    fn unsafe_id(channel_type: &'static str, instance_id: &str) -> Self {
        Self {
            channel_type,
            instance_id: instance_id.to_string(),
            reason: ChannelInstanceProfileErrorReason::Unsafe,
        }
    }

    fn duplicate_id(channel_type: &'static str, instance_id: &str) -> Self {
        Self {
            channel_type,
            instance_id: instance_id.to_string(),
            reason: ChannelInstanceProfileErrorReason::Duplicate,
        }
    }
}

impl fmt::Display for ChannelInstanceProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.reason {
            ChannelInstanceProfileErrorReason::Empty => {
                write!(f, "{} channel instance id must not be empty", self.channel_type)
            }
            ChannelInstanceProfileErrorReason::Unsafe => write!(
                f,
                "{} channel instance id '{}' must not contain ':', '/' or '\\'",
                self.channel_type, self.instance_id
            ),
            ChannelInstanceProfileErrorReason::Duplicate => write!(
                f,
                "{} channel instance id '{}' is duplicated",
                self.channel_type, self.instance_id
            ),
        }
    }
}

impl std::error::Error for ChannelInstanceProfileError {}

/// 每个通道实例使用的智能体与完整模型引用；空值继承现有默认选择。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ChannelExecutionConfig {
    pub agent: Option<String>,
    pub model: Option<config_agent_profile::AgentModelReference>,
}

/// 通道配置总表。
///
/// 该结构把所有可选消息通道集中到一个位置，调用方可以按需启用其中任意子通道。
/// 某个字段为 `Some` 通常表示对应通道已配置并可初始化。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ChannelsConfig {
    /// 解密失败的运行期渠道实例；不持久化，不改变原始密文。
    #[serde(skip)]
    pub unavailable_channels: BTreeSet<String>,
    /// 是否启用 CLI 通道。
    pub cli: bool,
    /// Webhook 通道配置。
    pub webhook: Option<WebhookConfig>,
    /// 邮件通道配置，仅在非 WASM 平台可用。
    #[cfg(not(target_arch = "wasm32"))]
    pub email: Option<EmailConfig>,
    /// Feishu 通道配置。
    pub feishu: Option<FeishuConfig>,
    /// 命名 Feishu 通道实例配置。
    #[serde(default)]
    pub feishu_instances: Vec<FeishuInstanceConfig>,
    /// DingTalk 通道配置。
    pub dingtalk: Option<DingTalkConfig>,
    /// 命名 DingTalk 通道实例配置。
    #[serde(default)]
    pub dingtalk_instances: Vec<DingTalkInstanceConfig>,
    /// QQ 通道配置。
    pub qq: Option<QQConfig>,
    #[serde(default)]
    pub qq_instances: Vec<config_channel_services::QQInstanceConfig>,
    /// 企业微信 AI 机器人通道配置。
    pub wecom: Option<WeComConfig>,
    #[serde(default)]
    pub wecom_instances: Vec<config_channel_services::WeComInstanceConfig>,
    /// 定时任务通知实例的显示名称，以实例 ID 为键。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub wecom_cron_display_names: BTreeMap<String, String>,
    /// 仅用于结果投递，不注册接收监听器或项目绑定。
    #[serde(default)]
    pub wecom_webhook: Option<WeComWebhookConfig>,
    /// 微信 iLink 机器人通道配置。
    pub wechat: Option<WeChatConfig>,
    #[serde(default)]
    pub wechat_instances: Vec<config_channel_services::WeChatInstanceConfig>,
    /// 单条消息允许的处理超时，单位为秒。
    #[serde(default = "default_channel_message_timeout_secs")]
    pub message_timeout_secs: u64,
    /// 实例稳定标识（channel_type:instance_id）到注册项目 ID 的默认绑定。
    #[serde(default)]
    pub instance_default_projects: BTreeMap<String, String>,
    /// 实例稳定标识到任务执行配置的绑定。
    #[serde(default)]
    pub instance_execution: BTreeMap<String, ChannelExecutionConfig>,
    /// 通道运行时可选的项目目录覆盖值。
    pub project_dir: Option<PathBuf>,
}

impl Default for ChannelsConfig {
    fn default() -> Self {
        Self {
            unavailable_channels: BTreeSet::new(),
            cli: true,
            webhook: None,
            #[cfg(not(target_arch = "wasm32"))]
            email: None,
            feishu: None,
            feishu_instances: Vec::new(),
            dingtalk: None,
            dingtalk_instances: Vec::new(),
            qq: None,
            qq_instances: Vec::new(),
            wecom: None,
            wecom_instances: Vec::new(),
            wecom_cron_display_names: BTreeMap::new(),
            wecom_webhook: None,
            wechat: None,
            wechat_instances: Vec::new(),
            message_timeout_secs: default_channel_message_timeout_secs(),
            project_dir: None,
            instance_default_projects: BTreeMap::new(),
            instance_execution: BTreeMap::new(),
        }
    }
}

impl ChannelsConfig {
    /// 创建可实例化的配置快照，保留源配置中的故障凭据供用户修复。
    pub fn available_channels(&self) -> Self {
        let mut next = self.clone();
        for profile in &self.unavailable_channels {
            match profile.as_str() {
                "webhook:default" => next.webhook = None,
                "dingtalk:default" => next.dingtalk = None,
                "qq:default" => next.qq = None,
                "wecom:default" => next.wecom = None,
                "wecom_webhook:default" => next.wecom_webhook = None,
                "wechat:default" => next.wechat = None,
                _ => {}
            }
        }
        next.instance_default_projects
            .retain(|profile, _| !self.unavailable_channels.contains(profile));
        next.instance_execution.retain(|profile, _| !self.unavailable_channels.contains(profile));
        next.feishu_instances.retain(|instance| {
            !self.unavailable_channels.contains(&format!("feishu:{}", instance.id))
        });
        next.dingtalk_instances.retain(|instance| {
            !self.unavailable_channels.contains(&format!("dingtalk:{}", instance.id))
        });
        next.qq_instances
            .retain(|instance| !self.unavailable_channels.contains(&format!("qq:{}", instance.id)));
        next.wecom_instances.retain(|instance| {
            !self.unavailable_channels.contains(&format!("wecom:{}", instance.id))
        });
        next.wechat_instances.retain(|instance| {
            !self.unavailable_channels.contains(&format!("wechat:{}", instance.id))
        });
        next
    }

    /// 校验后更新绑定；错误不会改变原配置。项目存在性与租户权限由运行时验证。
    pub fn set_instance_default_project(
        &mut self,
        key: &str,
        project_id: &str,
    ) -> Result<(), String> {
        self.validate_instance_default_project(key, project_id)?;
        self.instance_default_projects.insert(key.to_string(), project_id.to_string());
        Ok(())
    }

    /// 拒绝持久化配置中的未知实例、非法键与路径形式的项目值。
    pub fn validate_instance_default_projects(&self) -> Result<(), String> {
        for (key, project_id) in &self.instance_default_projects {
            self.validate_instance_default_project(key, project_id)?;
        }
        Ok(())
    }

    fn validate_instance_default_project(&self, key: &str, project_id: &str) -> Result<(), String> {
        if project_id.trim().is_empty()
            || project_id != project_id.trim()
            || project_id.contains([':', '/', '\\'])
            || project_id == "."
            || project_id == ".."
        {
            return Err(
                "channel default project must be a nonempty registered project ID, not a path"
                    .into(),
            );
        }
        let profiles = self.resolve_channel_instance_profiles().map_err(|err| err.to_string())?;
        if !profiles.iter().any(|profile| profile.profile_ref == key) {
            return Err(format!("unknown channel instance binding: {key}"));
        }
        Ok(())
    }

    /// 拒绝不存在的实例与空白引用；可用性在所属项目的执行边界校验。
    pub fn validate_instance_execution(&self) -> Result<(), String> {
        if self.instance_execution.is_empty() {
            return Ok(());
        }
        let profiles = self.resolve_channel_instance_profiles().map_err(|err| err.to_string())?;
        for (key, execution) in &self.instance_execution {
            if !profiles.iter().any(|profile| &profile.profile_ref == key) {
                return Err(format!("unknown channel execution binding: {key}"));
            }
            let valid = |value: &str| !value.trim().is_empty() && value == value.trim();
            if execution.agent.as_deref().is_some_and(|agent| !valid(agent))
                || execution
                    .model
                    .as_ref()
                    .is_some_and(|model| !valid(&model.provider) || !valid(&model.model))
            {
                return Err(format!("invalid channel agent or model reference: {key}"));
            }
        }
        Ok(())
    }

    /// 解析已配置的通道实例，并返回稳定 profile ref。
    pub fn resolve_channel_instance_profiles(
        &self,
    ) -> Result<Vec<ChannelInstanceProfile>, ChannelInstanceProfileError> {
        let mut profiles = Vec::new();

        push_instance_profiles(
            &mut profiles,
            "feishu",
            self.feishu.is_some(),
            self.feishu_instances.iter().map(|instance| instance.id.as_str()),
        )?;
        push_instance_profiles(
            &mut profiles,
            "dingtalk",
            self.dingtalk.is_some(),
            self.dingtalk_instances.iter().map(|instance| instance.id.as_str()),
        )?;

        push_instance_profiles(
            &mut profiles,
            "qq",
            self.qq.is_some(),
            self.qq_instances.iter().map(|instance| instance.id.as_str()),
        )?;

        push_instance_profiles(
            &mut profiles,
            "wecom",
            self.wecom.is_some(),
            self.wecom_instances.iter()
                .filter(|instance| !config_channel_services::WeComConfig::is_cron_instance(&instance.id))
                .map(|instance| instance.id.as_str()),
        )?;

        push_instance_profiles(
            &mut profiles,
            "wechat",
            self.wechat.is_some(),
            self.wechat_instances.iter().map(|instance| instance.id.as_str()),
        )?;

        for (channel_type, configured) in [
            ("webhook", self.webhook.is_some()),
            #[cfg(not(target_arch = "wasm32"))]
            ("email", self.email.is_some()),
        ] {
            if configured {
                push_instance_profiles(&mut profiles, channel_type, true, std::iter::empty())?;
            }
        }

        Ok(profiles)
    }
}

fn push_instance_profiles<'a>(
    profiles: &mut Vec<ChannelInstanceProfile>,
    channel_type: &'static str,
    has_legacy_instance: bool,
    instance_ids: impl Iterator<Item = &'a str>,
) -> Result<(), ChannelInstanceProfileError> {
    let mut seen = BTreeSet::new();

    if has_legacy_instance {
        push_instance_profile(profiles, &mut seen, channel_type, DEFAULT_CHANNEL_INSTANCE_ID)?;
    }

    for instance_id in instance_ids {
        push_instance_profile(profiles, &mut seen, channel_type, instance_id)?;
    }

    Ok(())
}

fn push_instance_profile(
    profiles: &mut Vec<ChannelInstanceProfile>,
    seen: &mut BTreeSet<String>,
    channel_type: &'static str,
    instance_id: &str,
) -> Result<(), ChannelInstanceProfileError> {
    validate_instance_id(channel_type, instance_id)?;

    if !seen.insert(instance_id.to_string()) {
        return Err(ChannelInstanceProfileError::duplicate_id(channel_type, instance_id));
    }

    profiles.push(ChannelInstanceProfile {
        channel_type,
        instance_id: instance_id.to_string(),
        profile_ref: format!("{channel_type}:{instance_id}"),
    });
    Ok(())
}

fn validate_instance_id(
    channel_type: &'static str,
    instance_id: &str,
) -> Result<(), ChannelInstanceProfileError> {
    if instance_id.trim().is_empty() {
        return Err(ChannelInstanceProfileError::empty_id(channel_type));
    }

    if instance_id.contains([':', '/', '\\']) {
        return Err(ChannelInstanceProfileError::unsafe_id(channel_type, instance_id));
    }

    Ok(())
}

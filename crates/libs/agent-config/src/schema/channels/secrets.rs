//! 渠道配置敏感信息加密/解密模块
//!
//! 本模块提供了对各个通信渠道配置中敏感信息（如令牌、密钥、密码等）进行
//! 加密和解密的功能。这是安全配置管理的关键组件，确保敏感数据在存储时
//! 得到保护。
//!
//! # 主要功能
//!
//! - **解密**：将加密存储的敏感信息还原为明文，供运行时使用
//! - **加密**：将明文敏感信息加密存储，保护配置安全
//!
//! # 支持的渠道
//!
//! 本模块处理以下渠道的敏感信息：
//! - **Webhook**：Webhook 密钥（secret）
//! - **飞书**：应用密钥、加密密钥、验证令牌
//! - **DingTalk（钉钉）**：客户端密钥
//! - **QQ**：应用密钥
//!
//! # 安全考虑
//!
//! - 使用 `SecretStore` 进行安全的加密/解密操作
//! - 敏感字段使用可选加密/解密，支持空值处理
//! - 每个字段都有唯一的配置路径标识，用于错误追踪

use crate::schema::ChannelsConfig;
use crate::schema::channels::helpers::{
    decrypt_optional_secret, decrypt_secret, encrypt_optional_secret, encrypt_secret,
};
use secret_store::secrets::SecretStore;
use anyhow::Result;

fn channel_instance_secret_path(channel_type: &str, instance_id: &str, field_name: &str) -> String {
    format!("config.channels_config.{channel_type}_instances.{instance_id}.{field_name}")
}

/// 解密所有渠道配置中的敏感信息
///
/// 此函数遍历 `ChannelsConfig` 中的各个渠道配置，对每个渠道的敏感字段
/// 进行解密操作。解密后的明文值将替换原有的加密值。
///
/// # 参数
///
/// - `store`：安全存储实例，提供解密功能
/// - `channels`：可变的渠道配置引用，解密后的值将直接写入此配置
///
/// # 返回值
///
/// - `Ok(())`：所有敏感信息解密成功
/// - `Err(e)`：解密过程中发生错误
///
/// # 错误处理
///
/// 当解密失败时，函数会返回错误，包含具体的配置路径信息，
/// 便于定位问题所在。
///
/// # 示例
///
/// ```ignore
/// use secret_store::secrets::SecretStore;
/// use crate::schema::ChannelsConfig;
///
/// let store = SecretStore::new(encryption_key);
/// let mut config: ChannelsConfig = load_config()?;
///
/// // 解密所有渠道的敏感信息
/// decrypt_channel_secrets(&store, &mut config)?;
///
/// // 现在可以安全地使用 config 中的明文凭证
/// ```
///
/// # 安全说明
///
/// - 解密后的明文值仅在内存中存在，不应被持久化
/// - 解密后的配置应谨慎处理，避免泄露
pub fn decrypt_channel_secrets(store: &SecretStore, channels: &mut ChannelsConfig) -> Result<()> {
    channels.resolve_channel_instance_profiles()?;

    // 解密 Webhook 渠道配置
    // secret 是可选项，某些 Webhook 可能不需要验证
    if let Some(ref mut webhook) = channels.webhook {
        decrypt_optional_secret(
            store,
            &mut webhook.secret,
            "config.channels_config.webhook.secret",
        )?;
    }

    // 解密 飞书渠道配置
    // app_secret 是必填项，其他字段是可选项
    for feishu in &mut channels.feishu_instances {
        let app_secret_path = channel_instance_secret_path("feishu", &feishu.id, "app_secret");
        decrypt_secret(store, &mut feishu.config.app_secret, &app_secret_path)?;

        let encrypt_key_path = channel_instance_secret_path("feishu", &feishu.id, "encrypt_key");
        decrypt_optional_secret(store, &mut feishu.config.encrypt_key, &encrypt_key_path)?;

        let verification_token_path =
            channel_instance_secret_path("feishu", &feishu.id, "verification_token");
        decrypt_optional_secret(
            store,
            &mut feishu.config.verification_token,
            &verification_token_path,
        )?;
    }

    // 解密 DingTalk（钉钉）渠道配置
    // client_secret 是必填项
    if let Some(ref mut dingtalk) = channels.dingtalk {
        decrypt_secret(
            store,
            &mut dingtalk.client_secret,
            "config.channels_config.dingtalk.client_secret",
        )?;
    }
    for dingtalk in &mut channels.dingtalk_instances {
        let path = channel_instance_secret_path("dingtalk", &dingtalk.id, "client_secret");
        decrypt_secret(store, &mut dingtalk.config.client_secret, &path)?;
    }

    // 解密 QQ 渠道配置
    // app_secret 是必填项
    if let Some(ref mut qq) = channels.qq {
        decrypt_secret(store, &mut qq.app_secret, "config.channels_config.qq.app_secret")?;
    }
    for instance in &mut channels.qq_instances {
        let path = channel_instance_secret_path("qq", &instance.id, "app_secret");
        decrypt_secret(store, &mut instance.config.app_secret, &path)?;
    }

    if let Some(ref mut wecom) = channels.wecom {
        decrypt_secret(store, &mut wecom.secret, "config.channels_config.wecom.secret")?;
    }
    for instance in &mut channels.wecom_instances {
        let path = channel_instance_secret_path("wecom", &instance.id, "secret");
        decrypt_secret(store, &mut instance.config.secret, &path)?;
    }
    if let Some(ref mut wecom_webhook) = channels.wecom_webhook {
        decrypt_secret(
            store,
            &mut wecom_webhook.webhook_url,
            "config.channels_config.wecom_webhook.webhook_url",
        )?;
        if wecom_webhook.webhook_url.contains('*') {
            anyhow::bail!(
                "config.channels_config.wecom_webhook.webhook_url contains a masked placeholder"
            );
        }
    }
    if let Some(ref mut wechat) = channels.wechat {
        decrypt_secret(store, &mut wechat.bot_token, "config.channels_config.wechat.bot_token")?;
    }
    for instance in &mut channels.wechat_instances {
        let path = channel_instance_secret_path("wechat", &instance.id, "bot_token");
        decrypt_secret(store, &mut instance.config.bot_token, &path)?;
    }

    Ok(())
}

/// 加密所有渠道配置中的敏感信息
///
/// 此函数遍历 `ChannelsConfig` 中的各个渠道配置，对每个渠道的敏感字段
/// 进行加密操作。加密后的密文值将替换原有的明文值，用于安全存储。
///
/// # 参数
///
/// - `store`：安全存储实例，提供加密功能
/// - `channels`：可变的渠道配置引用，加密后的值将直接写入此配置
///
/// # 返回值
///
/// - `Ok(())`：所有敏感信息加密成功
/// - `Err(e)`：加密过程中发生错误
///
/// # 错误处理
///
/// 当加密失败时，函数会返回错误，包含具体的配置路径信息，
/// 便于定位问题所在。
///
/// # 示例
///
/// ```ignore
/// use secret_store::secrets::SecretStore;
/// use crate::schema::ChannelsConfig;
///
/// let store = SecretStore::new(encryption_key);
/// let mut config: ChannelsConfig = load_config()?;
///
/// // 在保存配置前，加密所有敏感信息
/// encrypt_channel_secrets(&store, &mut config)?;
///
/// // 现在可以安全地将 config 持久化到存储
/// save_config(&config)?;
/// ```
///
/// # 使用场景
///
/// - 配置文件保存前的预处理
/// - 敏感信息更新后的重新加密
/// - 配置迁移或备份时的数据保护
///
/// # 安全说明
///
/// - 加密后应确保原始明文不被泄露
/// - 加密操作应在受限环境中进行
pub fn encrypt_channel_secrets(store: &SecretStore, channels: &mut ChannelsConfig) -> Result<()> {
    channels.resolve_channel_instance_profiles()?;

    // 加密 Webhook 渠道配置
    // secret 是可选项
    if let Some(ref mut webhook) = channels.webhook {
        encrypt_optional_secret(
            store,
            &mut webhook.secret,
            "config.channels_config.webhook.secret",
        )?;
    }

    // 加密 飞书渠道配置
    // app_secret 是必填项，其他字段是可选项
    for feishu in &mut channels.feishu_instances {
        let app_secret_path = channel_instance_secret_path("feishu", &feishu.id, "app_secret");
        encrypt_secret(store, &mut feishu.config.app_secret, &app_secret_path)?;

        let encrypt_key_path = channel_instance_secret_path("feishu", &feishu.id, "encrypt_key");
        encrypt_optional_secret(store, &mut feishu.config.encrypt_key, &encrypt_key_path)?;

        let verification_token_path =
            channel_instance_secret_path("feishu", &feishu.id, "verification_token");
        encrypt_optional_secret(
            store,
            &mut feishu.config.verification_token,
            &verification_token_path,
        )?;
    }

    // 加密 DingTalk（钉钉）渠道配置
    // client_secret 是必填项
    if let Some(ref mut dingtalk) = channels.dingtalk {
        encrypt_secret(
            store,
            &mut dingtalk.client_secret,
            "config.channels_config.dingtalk.client_secret",
        )?;
    }
    for dingtalk in &mut channels.dingtalk_instances {
        let path = channel_instance_secret_path("dingtalk", &dingtalk.id, "client_secret");
        encrypt_secret(store, &mut dingtalk.config.client_secret, &path)?;
    }

    // 加密 QQ 渠道配置
    // app_secret 是必填项
    if let Some(ref mut qq) = channels.qq {
        encrypt_secret(store, &mut qq.app_secret, "config.channels_config.qq.app_secret")?;
    }
    for instance in &mut channels.qq_instances {
        let path = channel_instance_secret_path("qq", &instance.id, "app_secret");
        encrypt_secret(store, &mut instance.config.app_secret, &path)?;
    }

    if let Some(ref mut wecom) = channels.wecom {
        encrypt_secret(store, &mut wecom.secret, "config.channels_config.wecom.secret")?;
    }
    for instance in &mut channels.wecom_instances {
        let path = channel_instance_secret_path("wecom", &instance.id, "secret");
        encrypt_secret(store, &mut instance.config.secret, &path)?;
    }
    if let Some(ref mut wecom_webhook) = channels.wecom_webhook {
        if wecom_webhook.webhook_url.contains('*') {
            anyhow::bail!(
                "config.channels_config.wecom_webhook.webhook_url contains a masked placeholder"
            );
        }
        encrypt_secret(
            store,
            &mut wecom_webhook.webhook_url,
            "config.channels_config.wecom_webhook.webhook_url",
        )?;
    }
    if let Some(ref mut wechat) = channels.wechat {
        encrypt_secret(store, &mut wechat.bot_token, "config.channels_config.wechat.bot_token")?;
    }
    for instance in &mut channels.wechat_instances {
        let path = channel_instance_secret_path("wechat", &instance.id, "bot_token");
        encrypt_secret(store, &mut instance.config.bot_token, &path)?;
    }

    Ok(())
}

/// Restore credentials from the same instance in the current configuration.
pub fn restore_masked_channel_credentials(incoming: &mut ChannelsConfig, current: &ChannelsConfig) {
    fn restore(value: &mut String, previous: Option<&str>) {
        if value == "***MASKED***" {
            *value = previous.unwrap_or_default().to_owned();
        }
    }

    if let Some(wecom) = incoming.wecom.as_mut() {
        restore(&mut wecom.secret, current.wecom.as_ref().map(|config| config.secret.as_str()));
    }
    if let Some(webhook) = incoming.wecom_webhook.as_mut() {
        restore(
            &mut webhook.webhook_url,
            current.wecom_webhook.as_ref().map(|config| config.webhook_url.as_str()),
        );
    }
    for instance in &mut incoming.qq_instances {
        let previous = current
            .qq_instances
            .iter()
            .find(|previous| previous.id == instance.id)
            .map(|previous| previous.config.app_secret.as_str());
        restore(&mut instance.config.app_secret, previous);
    }
    for instance in &mut incoming.wecom_instances {
        let previous = current
            .wecom_instances
            .iter()
            .find(|previous| previous.id == instance.id)
            .map(|previous| previous.config.secret.as_str());
        restore(&mut instance.config.secret, previous);
    }
    for instance in &mut incoming.wechat_instances {
        let previous = current
            .wechat_instances
            .iter()
            .find(|previous| previous.id == instance.id)
            .map(|previous| previous.config.bot_token.as_str());
        restore(&mut instance.config.bot_token, previous);
    }
}

use crate::schema::ChannelsConfig;
use crate::schema::channels::helpers::{
    decrypt_optional_secret, decrypt_secret, encrypt_optional_secret, encrypt_secret,
};
use secret_store::secrets::SecretStore;
use anyhow::Result;

fn channel_instance_secret_path(channel_type: &str, instance_id: &str, field_name: &str) -> String {
    format!("config.channels_config.{channel_type}_instances.{instance_id}.{field_name}")
}

pub fn decrypt_channel_secrets(store: &SecretStore, channels: &mut ChannelsConfig) -> Result<()> {
    channels.resolve_channel_instance_profiles()?;

    if let Some(ref mut webhook) = channels.webhook {
        decrypt_optional_secret(
            store,
            &mut webhook.secret,
            "config.channels_config.webhook.secret",
        )?;
    }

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

pub fn encrypt_channel_secrets(store: &SecretStore, channels: &mut ChannelsConfig) -> Result<()> {
    channels.resolve_channel_instance_profiles()?;

    if let Some(ref mut webhook) = channels.webhook {
        encrypt_optional_secret(
            store,
            &mut webhook.secret,
            "config.channels_config.webhook.secret",
        )?;
    }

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

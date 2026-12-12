use agent_config::runtime::Config;

pub const MASKED_SECRET: &str = "***MASKED***";

fn is_masked_secret(value: &str) -> bool {
    value == MASKED_SECRET
}

fn mask_optional_secret(value: &mut Option<String>) {
    if value.is_some() {
        *value = Some(MASKED_SECRET.to_string());
    }
}

fn mask_required_secret(value: &mut String) {
    if !value.is_empty() {
        *value = MASKED_SECRET.to_string();
    }
}

fn mask_vec_secrets(values: &mut [String]) {
    for value in values.iter_mut() {
        if !value.is_empty() {
            *value = MASKED_SECRET.to_string();
        }
    }
}

#[allow(clippy::ref_option)]
fn restore_optional_secret(value: &mut Option<String>, current: &Option<String>) {
    if value.as_deref().is_some_and(is_masked_secret) {
        *value = current.clone();
    }
}

fn restore_required_secret(value: &mut String, current: &str) {
    if is_masked_secret(value) {
        *value = current.to_string();
    }
}

fn restore_vec_secrets(values: &mut [String], current: &[String]) {
    for (idx, value) in values.iter_mut().enumerate() {
        if is_masked_secret(value) {
            if let Some(existing) = current.get(idx) {
                *value = existing.clone();
            }
        }
    }
}

pub fn mask_sensitive_fields(config: &Config) -> Config {
    let mut masked = config.clone();

    mask_optional_secret(&mut masked.api_key);
    mask_vec_secrets(&mut masked.gateway.paired_tokens);

    mask_optional_secret(&mut masked.proxy.http_proxy);
    mask_optional_secret(&mut masked.proxy.https_proxy);
    mask_optional_secret(&mut masked.proxy.all_proxy);

    mask_optional_secret(&mut masked.browser.computer_use.api_key);
    mask_optional_secret(&mut masked.web_fetch.api_key);
    mask_optional_secret(&mut masked.web_search.api_key);
    mask_optional_secret(&mut masked.web_search.brave_api_key);

    mask_optional_secret(&mut masked.storage.provider.config.db_url);

    if let Some(cloudflare) = masked.tunnel.cloudflare.as_mut() {
        mask_required_secret(&mut cloudflare.token);
    }
    if let Some(ngrok) = masked.tunnel.ngrok.as_mut() {
        mask_required_secret(&mut ngrok.auth_token);
    }
    if let Some(custom) = masked.tunnel.custom.as_mut() {
        mask_optional_secret(&mut custom.auth_token);
    }

    for route in &mut masked.embedding_routes {
        mask_optional_secret(&mut route.api_key);
    }

    if let Some(webhook) = masked.channels_config.webhook.as_mut() {
        mask_optional_secret(&mut webhook.secret);
    }

    if let Some(email) = masked.channels_config.email.as_mut() {
        mask_required_secret(&mut email.password);
    }

    if let Some(feishu) = masked.channels_config.feishu.as_mut() {
        mask_required_secret(&mut feishu.app_secret);
        mask_optional_secret(&mut feishu.encrypt_key);
        mask_optional_secret(&mut feishu.verification_token);
    }

    if let Some(dingtalk) = masked.channels_config.dingtalk.as_mut() {
        mask_required_secret(&mut dingtalk.client_secret);
    }

    if let Some(qq) = masked.channels_config.qq.as_mut() {
        mask_required_secret(&mut qq.app_secret);
    }

    if let Some(wecom) = masked.channels_config.wecom.as_mut() {
        mask_required_secret(&mut wecom.secret);
    }
    if let Some(wecom_webhook) = masked.channels_config.wecom_webhook.as_mut() {
        mask_required_secret(&mut wecom_webhook.webhook_url);
    }

    for instance in &mut masked.channels_config.qq_instances {
        mask_required_secret(&mut instance.config.app_secret);
    }

    for instance in &mut masked.channels_config.wecom_instances {
        mask_required_secret(&mut instance.config.secret);
    }

    for instance in &mut masked.channels_config.wechat_instances {
        mask_required_secret(&mut instance.config.bot_token);
    }

    masked
}

fn restore_masked_sensitive_fields(incoming: &mut Config, current: &Config) {
    restore_optional_secret(&mut incoming.api_key, &current.api_key);
    restore_vec_secrets(&mut incoming.gateway.paired_tokens, &current.gateway.paired_tokens);

    restore_optional_secret(&mut incoming.proxy.http_proxy, &current.proxy.http_proxy);
    restore_optional_secret(&mut incoming.proxy.https_proxy, &current.proxy.https_proxy);
    restore_optional_secret(&mut incoming.proxy.all_proxy, &current.proxy.all_proxy);

    restore_optional_secret(
        &mut incoming.browser.computer_use.api_key,
        &current.browser.computer_use.api_key,
    );
    restore_optional_secret(&mut incoming.web_fetch.api_key, &current.web_fetch.api_key);
    restore_optional_secret(&mut incoming.web_search.api_key, &current.web_search.api_key);
    restore_optional_secret(
        &mut incoming.web_search.brave_api_key,
        &current.web_search.brave_api_key,
    );

    restore_optional_secret(
        &mut incoming.storage.provider.config.db_url,
        &current.storage.provider.config.db_url,
    );

    if let (Some(incoming_tunnel), Some(current_tunnel)) =
        (incoming.tunnel.cloudflare.as_mut(), current.tunnel.cloudflare.as_ref())
    {
        restore_required_secret(&mut incoming_tunnel.token, &current_tunnel.token);
    }
    if let (Some(incoming_tunnel), Some(current_tunnel)) =
        (incoming.tunnel.ngrok.as_mut(), current.tunnel.ngrok.as_ref())
    {
        restore_required_secret(&mut incoming_tunnel.auth_token, &current_tunnel.auth_token);
    }
    if let (Some(incoming_tunnel), Some(current_tunnel)) =
        (incoming.tunnel.custom.as_mut(), current.tunnel.custom.as_ref())
    {
        restore_optional_secret(&mut incoming_tunnel.auth_token, &current_tunnel.auth_token);
    }

    for incoming_route in &mut incoming.embedding_routes {
        let Some(current_route) =
            current.embedding_routes.iter().find(|route| route.hint == incoming_route.hint)
        else {
            continue;
        };
        restore_optional_secret(&mut incoming_route.api_key, &current_route.api_key);
    }

    if let (Some(incoming_ch), Some(current_ch)) =
        (incoming.channels_config.webhook.as_mut(), current.channels_config.webhook.as_ref())
    {
        restore_optional_secret(&mut incoming_ch.secret, &current_ch.secret);
    }

    if let (Some(incoming_ch), Some(current_ch)) =
        (incoming.channels_config.email.as_mut(), current.channels_config.email.as_ref())
    {
        restore_required_secret(&mut incoming_ch.password, &current_ch.password);
    }

    if let (Some(incoming_ch), Some(current_ch)) =
        (incoming.channels_config.feishu.as_mut(), current.channels_config.feishu.as_ref())
    {
        restore_required_secret(&mut incoming_ch.app_secret, &current_ch.app_secret);
        restore_optional_secret(&mut incoming_ch.encrypt_key, &current_ch.encrypt_key);
        restore_optional_secret(
            &mut incoming_ch.verification_token,
            &current_ch.verification_token,
        );
    }

    if let (Some(incoming_ch), Some(current_ch)) =
        (incoming.channels_config.dingtalk.as_mut(), current.channels_config.dingtalk.as_ref())
    {
        restore_required_secret(&mut incoming_ch.client_secret, &current_ch.client_secret);
    }

    if let (Some(incoming_ch), Some(current_ch)) =
        (incoming.channels_config.qq.as_mut(), current.channels_config.qq.as_ref())
    {
        restore_required_secret(&mut incoming_ch.app_secret, &current_ch.app_secret);
    }

    agent_config::schema::restore_masked_channel_credentials(
        &mut incoming.channels_config,
        &current.channels_config,
    );

}

pub fn hydrate_config_for_save(mut incoming: Config, current: &Config) -> Config {
    restore_masked_sensitive_fields(&mut incoming, current);

    incoming.config_path = current.config_path.clone();
    incoming.workspace_dir = current.workspace_dir.clone();

    incoming
}

#[cfg(test)]
#[path = "secrets_tests.rs"]
mod secrets_tests;

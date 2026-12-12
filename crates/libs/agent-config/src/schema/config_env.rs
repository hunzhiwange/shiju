use config_aggregate::Config;

use config_proxy::*;
use config_skills::parse_skills_prompt_injection_mode;

pub struct EnvironmentHost {
    pub apply_named_profile: fn(&mut Config),
    pub apply_workspace: fn(&mut Config, &str),
    pub validate_proxy: fn(&ProxyConfig) -> anyhow::Result<()>,
    pub apply_proxy: fn(&ProxyConfig),
    pub set_proxy: fn(ProxyConfig),
    pub parse_proxy_enabled: fn(&str) -> Option<bool>,
    pub parse_proxy_scope: fn(&str) -> Option<ProxyScope>,
}

pub fn apply_env_overrides(config: &mut Config, host: &EnvironmentHost) {
    if let Ok(key) = std::env::var("VIBEWINDOW_API_KEY").or_else(|_| std::env::var("API_KEY"))
        && !key.is_empty()
    {
        config.api_key = Some(key);
    }

    if let Ok(provider) = std::env::var("VIBEWINDOW_PROVIDER") {
        if !provider.is_empty() {
            config.default_provider = Some(provider);
        }
    } else if let Ok(provider) =
        std::env::var("VIBEWINDOW_MODEL_PROVIDER").or_else(|_| std::env::var("MODEL_PROVIDER"))
    {
        if !provider.is_empty() {
            config.default_provider = Some(provider);
        }
    } else if let Ok(provider) = std::env::var("PROVIDER") {
        let should_apply_legacy_provider = config
            .default_provider
            .as_deref()
            .is_none_or(|configured| configured.trim().eq_ignore_ascii_case("shiju"));
        if should_apply_legacy_provider && !provider.is_empty() {
            config.default_provider = Some(provider);
        }
    }

    if let Ok(model) = std::env::var("VIBEWINDOW_MODEL").or_else(|_| std::env::var("MODEL"))
        && !model.is_empty()
    {
        config.default_model = Some(model);
    }

    (host.apply_named_profile)(config);

    if let Ok(workspace) = std::env::var("VIBEWINDOW_WORKSPACE") {
        (host.apply_workspace)(config, &workspace);
    }

    if let Ok(mode) = std::env::var("VIBEWINDOW_SKILLS_PROMPT_MODE")
        && !mode.trim().is_empty()
    {
        if let Some(parsed) = parse_skills_prompt_injection_mode(&mode) {
            config.skills.prompt_injection_mode = parsed;
        } else {
            tracing::warn!(
                "忽略无效的 VIBEWINDOW_SKILLS_PROMPT_MODE 值（有效值：full|compact）"
            );
        }
    }

    if let Ok(port_str) =
        std::env::var("VIBEWINDOW_GATEWAY_PORT").or_else(|_| std::env::var("PORT"))
        && let Ok(port) = port_str.parse::<u16>()
    {
        config.gateway.port = port;
    }

    if let Ok(host) = std::env::var("VIBEWINDOW_GATEWAY_HOST").or_else(|_| std::env::var("HOST"))
        && !host.is_empty()
    {
        config.gateway.host = host;
    }

    if let Ok(val) = std::env::var("VIBEWINDOW_ALLOW_PUBLIC_BIND") {
        config.gateway.allow_public_bind = val == "1" || val.eq_ignore_ascii_case("true");
    }

    if let Ok(temp_str) = std::env::var("VIBEWINDOW_TEMPERATURE")
        && let Ok(temp) = temp_str.parse::<f64>()
            && (0.0..=2.0).contains(&temp)
    {
        config.default_temperature = temp;
    }

    if let Ok(flag) = std::env::var("VIBEWINDOW_MODEL_SUPPORT_VISION")
        .or_else(|_| std::env::var("MODEL_SUPPORT_VISION"))
    {
        let normalized = flag.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "1" | "true" | "yes" | "on" => config.model_support_vision = Some(true),
            "0" | "false" | "no" | "off" => config.model_support_vision = Some(false),
            _ => {}
        }
    }

    if let Ok(enabled) = std::env::var("VIBEWINDOW_WEB_SEARCH_ENABLED")
        .or_else(|_| std::env::var("WEB_SEARCH_ENABLED"))
    {
        config.web_search.enabled = enabled == "1" || enabled.eq_ignore_ascii_case("true");
    }

    if let Ok(provider) = std::env::var("VIBEWINDOW_WEB_SEARCH_PROVIDER")
        .or_else(|_| std::env::var("WEB_SEARCH_PROVIDER"))
    {
        let provider = provider.trim();
        if !provider.is_empty() {
            config.web_search.provider = provider.to_string();
        }
    }

    if let Ok(api_key) =
        std::env::var("VIBEWINDOW_BRAVE_API_KEY").or_else(|_| std::env::var("BRAVE_API_KEY"))
    {
        let api_key = api_key.trim();
        if !api_key.is_empty() {
            config.web_search.brave_api_key = Some(api_key.to_string());
        }
    }

    if let Ok(max_results) = std::env::var("VIBEWINDOW_WEB_SEARCH_MAX_RESULTS")
        .or_else(|_| std::env::var("WEB_SEARCH_MAX_RESULTS"))
        && let Ok(max_results) = max_results.parse::<usize>()
            && (1..=10).contains(&max_results)
    {
        config.web_search.max_results = max_results;
    }

    if let Ok(timeout_secs) = std::env::var("VIBEWINDOW_WEB_SEARCH_TIMEOUT_SECS")
        .or_else(|_| std::env::var("WEB_SEARCH_TIMEOUT_SECS"))
        && let Ok(timeout_secs) = timeout_secs.parse::<u64>()
            && timeout_secs > 0
    {
        config.web_search.timeout_secs = timeout_secs;
    }

    if let Ok(provider) = std::env::var("VIBEWINDOW_STORAGE_PROVIDER") {
        let provider = provider.trim();
        if !provider.is_empty() {
            config.storage.provider.config.provider = provider.to_string();
        }
    }

    if let Ok(db_url) = std::env::var("VIBEWINDOW_STORAGE_DB_URL") {
        let db_url = db_url.trim();
        if !db_url.is_empty() {
            config.storage.provider.config.db_url = Some(db_url.to_string());
        }
    }

    if let Ok(timeout_secs) = std::env::var("VIBEWINDOW_STORAGE_CONNECT_TIMEOUT_SECS")
        && let Ok(timeout_secs) = timeout_secs.parse::<u64>()
            && timeout_secs > 0
    {
        config.storage.provider.config.connect_timeout_secs = Some(timeout_secs);
    }

    let explicit_proxy_enabled =
        std::env::var("VIBEWINDOW_PROXY_ENABLED").ok().as_deref().and_then(host.parse_proxy_enabled);
    if let Some(enabled) = explicit_proxy_enabled {
        config.proxy.enabled = enabled;
    }

    let mut proxy_url_overridden = false;
    if let Ok(proxy_url) =
        std::env::var("VIBEWINDOW_HTTP_PROXY").or_else(|_| std::env::var("HTTP_PROXY"))
    {
        config.proxy.http_proxy = normalize_proxy_url_option(Some(&proxy_url));
        proxy_url_overridden = true;
    }
    if let Ok(proxy_url) =
        std::env::var("VIBEWINDOW_HTTPS_PROXY").or_else(|_| std::env::var("HTTPS_PROXY"))
    {
        config.proxy.https_proxy = normalize_proxy_url_option(Some(&proxy_url));
        proxy_url_overridden = true;
    }
    if let Ok(proxy_url) =
        std::env::var("VIBEWINDOW_ALL_PROXY").or_else(|_| std::env::var("ALL_PROXY"))
    {
        config.proxy.all_proxy = normalize_proxy_url_option(Some(&proxy_url));
        proxy_url_overridden = true;
    }
    if let Ok(no_proxy) =
        std::env::var("VIBEWINDOW_NO_PROXY").or_else(|_| std::env::var("NO_PROXY"))
    {
        config.proxy.no_proxy = normalize_no_proxy_list(vec![no_proxy]);
    }

    if explicit_proxy_enabled.is_none() && proxy_url_overridden && config.proxy.has_any_proxy_url()
    {
        config.proxy.enabled = true;
    }

    if let Ok(scope_raw) = std::env::var("VIBEWINDOW_PROXY_SCOPE") {
        if let Some(scope) = (host.parse_proxy_scope)(&scope_raw) {
            config.proxy.scope = scope;
        } else {
            tracing::warn!(
                scope = %scope_raw,
                "忽略无效的 VIBEWINDOW_PROXY_SCOPE 值（有效值：environment|vibewindow|services）"
            );
        }
    }

    if let Ok(services_raw) = std::env::var("VIBEWINDOW_PROXY_SERVICES") {
        config.proxy.services = normalize_service_list(vec![services_raw]);
    }

    if let Err(error) = (host.validate_proxy)(&config.proxy) {
        tracing::warn!("无效的代理配置已忽略: {error}");
        config.proxy.enabled = false;
    }

    if config.proxy.enabled && config.proxy.scope == ProxyScope::Environment {
        (host.apply_proxy)(&config.proxy);
    }

    (host.set_proxy)(config.proxy.clone());
}

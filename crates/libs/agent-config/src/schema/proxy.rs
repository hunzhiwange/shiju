use anyhow::{Context, Result};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};

pub use config_proxy::*;

const RUNTIME_PROXY_CLIENT_CACHE_CAPACITY: usize = 16;

struct CachedProxyClient {
    client: reqwest::Client,
    last_used: AtomicU64,
}

static RUNTIME_PROXY_CONFIG: OnceLock<RwLock<ProxyConfig>> = OnceLock::new();
static RUNTIME_PROXY_CLIENT_CACHE: OnceLock<RwLock<HashMap<String, CachedProxyClient>>> =
    OnceLock::new();
static RUNTIME_PROXY_CACHE_TICK: AtomicU64 = AtomicU64::new(1);

pub fn validate_proxy_config(config: &ProxyConfig) -> Result<()> {
    for (field, value) in [
        ("http_proxy", config.http_proxy.as_deref()),
        ("https_proxy", config.https_proxy.as_deref()),
        ("all_proxy", config.all_proxy.as_deref()),
    ] {
        if let Some(url) = normalize_proxy_url_option(value) {
            validate_proxy_url(field, &url)?;
        }
    }

    for selector in config.normalized_services() {
        if !is_supported_proxy_service_selector(&selector) {
            anyhow::bail!(
                "Unsupported proxy service selector '{selector}'. Use tool `proxy_config` action `list_services` for valid values"
            );
        }
    }

    if config.enabled && !config.has_any_proxy_url() {
        anyhow::bail!(
            "Proxy is enabled but no proxy URL is configured. Set at least one of http_proxy, https_proxy, or all_proxy"
        );
    }

    if config.enabled
        && config.scope == ProxyScope::Services
        && config.normalized_services().is_empty()
    {
        anyhow::bail!(
            "proxy.scope='services' requires a non-empty proxy.services list when proxy is enabled"
        );
    }

    Ok(())
}

pub fn apply_proxy_to_reqwest_builder(
    config: &ProxyConfig,
    mut builder: reqwest::ClientBuilder,
    service_key: &str,
) -> reqwest::ClientBuilder {
    if !config.should_apply_to_service(service_key) {
        return builder;
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let no_proxy = no_proxy_value(config);

        if let Some(url) = normalize_proxy_url_option(config.all_proxy.as_deref()) {
            match reqwest::Proxy::all(&url) {
                Ok(proxy) => {
                    builder = builder.proxy(apply_no_proxy(proxy, no_proxy.clone()));
                }
                Err(error) => {
                    tracing::warn!(
                        proxy_url = %url,
                        service_key,
                        "Ignoring invalid all_proxy URL: {error}"
                    );
                }
            }
        }

        if let Some(url) = normalize_proxy_url_option(config.http_proxy.as_deref()) {
            match reqwest::Proxy::http(&url) {
                Ok(proxy) => {
                    builder = builder.proxy(apply_no_proxy(proxy, no_proxy.clone()));
                }
                Err(error) => {
                    tracing::warn!(
                        proxy_url = %url,
                        service_key,
                        "Ignoring invalid http_proxy URL: {error}"
                    );
                }
            }
        }

        if let Some(url) = normalize_proxy_url_option(config.https_proxy.as_deref()) {
            match reqwest::Proxy::https(&url) {
                Ok(proxy) => {
                    builder = builder.proxy(apply_no_proxy(proxy, no_proxy));
                }
                Err(error) => {
                    tracing::warn!(
                        proxy_url = %url,
                        service_key,
                        "Ignoring invalid https_proxy URL: {error}"
                    );
                }
            }
        }
    }

    builder
}

pub fn apply_proxy_to_process_env(config: &ProxyConfig) {
    set_proxy_env_pair("HTTP_PROXY", config.http_proxy.as_deref());
    set_proxy_env_pair("HTTPS_PROXY", config.https_proxy.as_deref());
    set_proxy_env_pair("ALL_PROXY", config.all_proxy.as_deref());

    let no_proxy_joined = {
        let mut list = config.normalized_no_proxy();
        if cfg!(target_os = "macos")
            && config.has_any_proxy_url()
            && !list.iter().any(|entry| matches!(entry.as_str(), "127.0.0.1" | "*"))
        {
            list.push("127.0.0.1".into());
        }
        (!list.is_empty()).then(|| list.join(","))
    };
    set_proxy_env_pair("NO_PROXY", no_proxy_joined.as_deref());
}

pub fn clear_proxy_env() {
    clear_proxy_env_pair("HTTP_PROXY");
    clear_proxy_env_pair("HTTPS_PROXY");
    clear_proxy_env_pair("ALL_PROXY");
    clear_proxy_env_pair("NO_PROXY");
}

#[cfg(not(target_arch = "wasm32"))]
fn no_proxy_value(config: &ProxyConfig) -> Option<reqwest::NoProxy> {
    let joined = {
        let list = config.normalized_no_proxy();
        (!list.is_empty()).then(|| list.join(","))
    };
    joined.as_deref().and_then(reqwest::NoProxy::from_string)
}

#[cfg(not(target_arch = "wasm32"))]
fn apply_no_proxy(proxy: reqwest::Proxy, no_proxy: Option<reqwest::NoProxy>) -> reqwest::Proxy {
    proxy.no_proxy(no_proxy)
}

fn validate_proxy_url(field: &str, url: &str) -> Result<()> {
    let parsed = reqwest::Url::parse(url)
        .with_context(|| format!("Invalid {field} URL: '{url}' is not a valid URL"))?;

    match parsed.scheme() {
        "http" | "https" | "socks5" | "socks5h" => {}
        scheme => {
            anyhow::bail!(
                "Invalid {field} URL scheme '{scheme}'. Allowed: http, https, socks5, socks5h"
            );
        }
    }

    if parsed.host_str().is_none() {
        anyhow::bail!("Invalid {field} URL: host is required");
    }

    Ok(())
}

fn set_proxy_env_pair(key: &str, value: Option<&str>) {
    let lowercase_key = key.to_ascii_lowercase();
    if let Some(value) = value.and_then(|candidate| normalize_proxy_url_option(Some(candidate))) {
        unsafe {
            std::env::set_var(key, &value);
            std::env::set_var(&lowercase_key, value);
        }
    } else {
        unsafe {
            std::env::remove_var(key);
            std::env::remove_var(&lowercase_key);
        }
    }
}

fn clear_proxy_env_pair(key: &str) {
    unsafe {
        std::env::remove_var(key);
        std::env::remove_var(key.to_ascii_lowercase());
    }
}

fn runtime_proxy_state() -> &'static RwLock<ProxyConfig> {
    RUNTIME_PROXY_CONFIG.get_or_init(|| RwLock::new(ProxyConfig::default()))
}

fn runtime_proxy_client_cache() -> &'static RwLock<HashMap<String, CachedProxyClient>> {
    RUNTIME_PROXY_CLIENT_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn clear_runtime_proxy_client_cache() {
    match runtime_proxy_client_cache().write() {
        Ok(mut guard) => {
            guard.clear();
        }
        Err(poisoned) => {
            poisoned.into_inner().clear();
        }
    }
}

fn runtime_proxy_cache_key(
    service_key: &str,
    timeout_secs: Option<u64>,
    connect_timeout_secs: Option<u64>,
) -> String {
    format!(
        "{}|timeout={}|connect_timeout={}",
        service_key.trim().to_ascii_lowercase(),
        timeout_secs.map(|value| value.to_string()).unwrap_or_else(|| "none".to_string()),
        connect_timeout_secs.map(|value| value.to_string()).unwrap_or_else(|| "none".to_string())
    )
}

fn runtime_proxy_cached_client(cache_key: &str) -> Option<reqwest::Client> {
    let read = |guard: &HashMap<String, CachedProxyClient>| {
        guard.get(cache_key).map(|entry| {
            entry
                .last_used
                .store(RUNTIME_PROXY_CACHE_TICK.fetch_add(1, Ordering::Relaxed), Ordering::Relaxed);
            entry.client.clone()
        })
    };
    match runtime_proxy_client_cache().read() {
        Ok(guard) => read(&guard),
        Err(poisoned) => read(&poisoned.into_inner()),
    }
}

fn set_runtime_proxy_cached_client(cache_key: String, client: reqwest::Client) {
    let insert = |guard: &mut HashMap<String, CachedProxyClient>| {
        if !guard.contains_key(&cache_key) && guard.len() >= RUNTIME_PROXY_CLIENT_CACHE_CAPACITY {
            if let Some(evict_key) = guard
                .iter()
                .min_by_key(|(_, entry)| entry.last_used.load(Ordering::Relaxed))
                .map(|(key, _)| key.clone())
            {
                guard.remove(&evict_key);
            }
        }
        let tick = RUNTIME_PROXY_CACHE_TICK.fetch_add(1, Ordering::Relaxed);
        guard.insert(cache_key, CachedProxyClient { client, last_used: AtomicU64::new(tick) });
    };
    match runtime_proxy_client_cache().write() {
        Ok(mut guard) => insert(&mut guard),
        Err(poisoned) => insert(&mut poisoned.into_inner()),
    }
}

pub fn set_runtime_proxy_config(config: ProxyConfig) {
    match runtime_proxy_state().write() {
        Ok(mut guard) => {
            *guard = config;
        }
        Err(poisoned) => {
            *poisoned.into_inner() = config;
        }
    }

    clear_runtime_proxy_client_cache();
}

pub fn runtime_proxy_config() -> ProxyConfig {
    match runtime_proxy_state().read() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

pub fn apply_runtime_proxy_to_builder(
    builder: reqwest::ClientBuilder,
    service_key: &str,
) -> reqwest::ClientBuilder {
    apply_proxy_to_reqwest_builder(&runtime_proxy_config(), builder, service_key)
}

pub fn build_runtime_proxy_client(service_key: &str) -> reqwest::Client {
    let cache_key = runtime_proxy_cache_key(service_key, None, None);
    if let Some(client) = runtime_proxy_cached_client(&cache_key) {
        return client;
    }

    let builder = apply_runtime_proxy_to_builder(reqwest::Client::builder(), service_key);
    let client = builder.build().unwrap_or_else(|error| {
        tracing::warn!(service_key, "Failed to build proxied client: {error}");
        reqwest::Client::new()
    });
    set_runtime_proxy_cached_client(cache_key, client.clone());
    client
}

pub fn build_runtime_proxy_client_with_timeouts(
    service_key: &str,
    timeout_secs: u64,
    connect_timeout_secs: u64,
) -> reqwest::Client {
    let cache_key =
        runtime_proxy_cache_key(service_key, Some(timeout_secs), Some(connect_timeout_secs));
    if let Some(client) = runtime_proxy_cached_client(&cache_key) {
        return client;
    }

    let builder = reqwest::Client::builder();
    #[cfg(not(target_arch = "wasm32"))]
    let builder = builder
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .connect_timeout(std::time::Duration::from_secs(connect_timeout_secs));
    let builder = apply_runtime_proxy_to_builder(builder, service_key);
    let client = builder.build().unwrap_or_else(|error| {
        tracing::warn!(service_key, "Failed to build proxied timeout client: {error}");
        reqwest::Client::new()
    });
    set_runtime_proxy_cached_client(cache_key, client.clone());
    client
}

pub fn parse_proxy_scope(raw: &str) -> Option<ProxyScope> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "environment" | "env" => Some(ProxyScope::Environment),
        "vibewindow" | "internal" | "core" => Some(ProxyScope::Vibewindow),
        "services" | "service" => Some(ProxyScope::Services),
        _ => None,
    }
}

pub fn parse_proxy_enabled(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
#[path = "proxy_tests.rs"]
mod proxy_tests;

#[cfg(test)]
pub(crate) fn global_runtime_proxy_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|error| error.into_inner())
}

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, RwLock};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

const MAX_CACHED_CLIENTS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum RedirectPolicyKind {
    None,
    Default,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ProxyFingerprint {
    http_proxy: Option<String>,
    https_proxy: Option<String>,
    all_proxy: Option<String>,
    no_proxy: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ClientCacheKey {
    proxy: Option<ProxyFingerprint>,
    redirect: RedirectPolicyKind,
    accept_invalid_certs: bool,
    connect_timeout_secs: Option<u64>,
    user_agent: Option<String>,
    include_default_headers: bool,
}

struct CachedClient {
    client: reqwest::Client,
    last_used: AtomicU64,
}

static CLIENT_CACHE: LazyLock<RwLock<HashMap<ClientCacheKey, CachedClient>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));
static CLIENT_CACHE_TICK: AtomicU64 = AtomicU64::new(1);

pub(crate) fn cached_http_client(
    proxy_service_key: Option<&str>,
    redirect: RedirectPolicyKind,
    connect_timeout_secs: Option<u64>,
    user_agent: Option<&str>,
    include_default_headers: bool,
) -> anyhow::Result<reqwest::Client> {
    let (proxy_config, proxy) = if let Some(service_key) = proxy_service_key {
        let config = agent_config::schema::runtime_proxy_config();
        if config.should_apply_to_service(service_key) {
            let fingerprint = ProxyFingerprint {
                http_proxy: agent_config::schema::normalize_proxy_url_option(
                    config.http_proxy.as_deref(),
                ),
                https_proxy: agent_config::schema::normalize_proxy_url_option(
                    config.https_proxy.as_deref(),
                ),
                all_proxy: agent_config::schema::normalize_proxy_url_option(
                    config.all_proxy.as_deref(),
                ),
                no_proxy: config.normalized_no_proxy(),
            };
            (Some((config, service_key)), Some(fingerprint))
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    let key = ClientCacheKey {
        proxy,
        redirect,
        accept_invalid_certs: false,
        connect_timeout_secs,
        user_agent: user_agent.map(ToOwned::to_owned),
        include_default_headers,
    };

    {
        let cache = CLIENT_CACHE.read().unwrap_or_else(|error| error.into_inner());
        if let Some(entry) = cache.get(&key) {
            entry
                .last_used
                .store(CLIENT_CACHE_TICK.fetch_add(1, Ordering::Relaxed), Ordering::Relaxed);
            return Ok(entry.client.clone());
        }
    }

    let mut builder = reqwest::Client::builder();

    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(secs) = connect_timeout_secs {
            builder = builder.connect_timeout(Duration::from_secs(secs));
        }
        if matches!(redirect, RedirectPolicyKind::None) {
            builder = builder.redirect(reqwest::redirect::Policy::none());
        }
    }

    #[cfg(target_arch = "wasm32")]
    let _ = (connect_timeout_secs, redirect);

    if let Some(ua) = user_agent {
        builder = builder.user_agent(ua);
    }
    if include_default_headers {
        builder = builder.default_headers(crate::http_headers::default_headers());
    }
    if let Some((config, service_key)) = proxy_config {
        builder =
            agent_config::schema::apply_proxy_to_reqwest_builder(&config, builder, service_key);
    }

    let client = builder.build().map_err(|error| anyhow::anyhow!(error.to_string()))?;

    {
        let mut cache = CLIENT_CACHE.write().unwrap_or_else(|error| error.into_inner());
        if !cache.contains_key(&key)
            && cache.len() >= MAX_CACHED_CLIENTS
            && let Some(evict_key) = cache
                .iter()
                .min_by_key(|(_, entry)| entry.last_used.load(Ordering::Relaxed))
                .map(|(k, _)| k.clone())
        {
            cache.remove(&evict_key);
        }
        let tick = CLIENT_CACHE_TICK.fetch_add(1, Ordering::Relaxed);
        cache.insert(key, CachedClient { client: client.clone(), last_used: AtomicU64::new(tick) });
    }

    Ok(client)
}

#[cfg(test)]
pub(crate) fn cached_client_count() -> usize {
    CLIENT_CACHE.read().unwrap_or_else(|error| error.into_inner()).len()
}

pub(crate) struct BoundedResponseText {
    pub(crate) text: String,
    pub(crate) truncated: bool,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn read_response_text_bounded(
    mut response: reqwest::Response,
    max_bytes: usize,
) -> anyhow::Result<BoundedResponseText> {
    let initial_cap = response
        .content_length()
        .and_then(|len| usize::try_from(len).ok())
        .map(|len| len.min(max_bytes))
        .unwrap_or_else(|| max_bytes.min(16 * 1024));
    let mut buf = Vec::with_capacity(initial_cap);
    let mut truncated = false;

    while let Some(chunk) = response.chunk().await? {
        let remaining = max_bytes.saturating_sub(buf.len());
        if chunk.len() > remaining {
            buf.extend_from_slice(&chunk[..remaining]);
            truncated = true;
            break;
        }
        buf.extend_from_slice(&chunk);
    }

    drop(response);

    let text = match String::from_utf8(buf) {
        Ok(text) => text,
        Err(error) => {
            let valid_up_to = error.utf8_error().valid_up_to();
            let bytes = error.into_bytes();
            if truncated && bytes.len().saturating_sub(valid_up_to) < 4 {
                String::from_utf8_lossy(&bytes[..valid_up_to]).into_owned()
            } else {
                String::from_utf8_lossy(&bytes).into_owned()
            }
        }
    };

    Ok(BoundedResponseText { text, truncated })
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn read_response_text_bounded(
    response: reqwest::Response,
    max_bytes: usize,
) -> anyhow::Result<BoundedResponseText> {
    let text = response.text().await?;
    if text.len() > max_bytes {
        let mut end = max_bytes;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        Ok(BoundedResponseText { text: text[..end].to_string(), truncated: true })
    } else {
        Ok(BoundedResponseText { text, truncated: false })
    }
}

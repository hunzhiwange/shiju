use once_cell::sync::Lazy;
use provider_request_identity::flag;
use provider_runtime_paths as global;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
#[cfg(target_arch = "wasm32")]
use std::sync::Mutex;
use std::time::SystemTime;

#[cfg(not(target_arch = "wasm32"))]
#[path = "models_cache.rs"]
mod native;

pub use model_reasoning::ReasoningOption;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubscriptionProfile {
    ChatGpt,
    Codex,
}

impl SubscriptionProfile {
    pub const fn provider_id(self) -> &'static str {
        match self {
            Self::ChatGpt => "openai-chatgpt",
            Self::Codex => "openai-codex",
        }
    }
}

pub use provider_model_catalog::{
    Model, ModelCost, ModelCostOver200k, ModelInterleaved, ModelLimit, ModelModalities,
    ModelProviderInfo, Provider,
};
pub use provider_model_catalog::{bundled_models, bundled_models_arc};

#[allow(dead_code)]
fn url() -> String {
    models_url(flag::VIBEWINDOW_MODELS_URL.as_deref())
}

fn models_url(configured: Option<&str>) -> String {
    configured.unwrap_or("https://models.dev").to_string()
}

#[allow(dead_code)]
fn cache_path() -> PathBuf {
    global::paths().cache.join("models.json")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelsRefreshStatus {
    Updated,
    Fresh,
    Disabled,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelsRefresh {
    pub status: ModelsRefreshStatus,
    pub fetched_at: Option<SystemTime>,
    pub last_error: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
pub struct ModelsSnapshot {
    pub providers: HashMap<String, Provider>,
    pub fetched_at: Option<SystemTime>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ModelsSnapshot {
    pub fn cache_is_stale(&self) -> Option<bool> {
        let elapsed = self.fetched_at?.elapsed().ok()?;
        Some(elapsed >= native::STALE_TIME)
    }
}

#[cfg(not(target_arch = "wasm32"))]
static CACHE: Lazy<Arc<native::ModelsCache>> = Lazy::new(|| {
    Arc::new(native::ModelsCache::new(
        cache_path(),
        flag::VIBEWINDOW_MODELS_PATH.as_ref().map(PathBuf::from),
        format!("{}/api.json", url()),
    ))
});

#[cfg(not(target_arch = "wasm32"))]
static CHATGPT_CACHE: Lazy<Arc<native::ModelsCache>> =
    Lazy::new(|| subscription_cache(SubscriptionProfile::ChatGpt));
#[cfg(not(target_arch = "wasm32"))]
static CODEX_CACHE: Lazy<Arc<native::ModelsCache>> =
    Lazy::new(|| subscription_cache(SubscriptionProfile::Codex));

#[cfg(not(target_arch = "wasm32"))]
fn subscription_cache(profile: SubscriptionProfile) -> Arc<native::ModelsCache> {
    Arc::new(native::ModelsCache::subscription(&global::paths().cache, &url(), profile))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn subscription_snapshot(
    profile: SubscriptionProfile,
    refresh: bool,
) -> Arc<ModelsSnapshot> {
    subscription_cache_for(profile)
        .subscription_snapshot(refresh, *flag::VIBEWINDOW_DISABLE_MODELS_FETCH)
        .await
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn cached_subscription_snapshot(profile: SubscriptionProfile) -> Arc<ModelsSnapshot> {
    subscription_cache_for(profile).snapshot().await
}

#[cfg(not(target_arch = "wasm32"))]
fn subscription_cache_for(profile: SubscriptionProfile) -> &'static Arc<native::ModelsCache> {
    match profile {
        SubscriptionProfile::ChatGpt => &CHATGPT_CACHE,
        SubscriptionProfile::Codex => &CODEX_CACHE,
    }
}

#[cfg(target_arch = "wasm32")]
static CACHE: Lazy<Mutex<Option<Arc<HashMap<String, Provider>>>>> = Lazy::new(|| Mutex::new(None));

pub fn invalidate_cache() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        CACHE.invalidate();
        for cache in [&CHATGPT_CACHE, &CODEX_CACHE].into_iter().filter_map(Lazy::get) {
            cache.invalidate();
        }
    }
    #[cfg(target_arch = "wasm32")]
    if let Ok(mut lock) = CACHE.lock() {
        *lock = None;
    }
}

pub async fn refresh() -> ModelsRefresh {
    #[cfg(not(target_arch = "wasm32"))]
    return CACHE.refresh(*flag::VIBEWINDOW_DISABLE_MODELS_FETCH).await;

    #[cfg(target_arch = "wasm32")]
    ModelsRefresh { status: ModelsRefreshStatus::Disabled, fetched_at: None, last_error: None }
}

#[cfg(target_arch = "wasm32")]
pub async fn providers_arc() -> Arc<HashMap<String, Provider>> {
    if let Ok(lock) = CACHE.lock()
        && let Some(v) = lock.as_ref()
    {
        return Arc::clone(v);
    }

    let data = bundled_models_arc();

    if let Ok(mut lock) = CACHE.lock() {
        *lock = Some(Arc::clone(&data));
    }

    data
}

#[cfg(target_arch = "wasm32")]
pub async fn get_provider(id: &str) -> Option<Provider> {
    providers_arc().await.get(id).cloned()
}

#[cfg(target_arch = "wasm32")]
pub async fn get() -> HashMap<String, Provider> {
    providers_arc().await.as_ref().clone()
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn snapshot() -> Arc<ModelsSnapshot> {
    CACHE.snapshot().await
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn providers_arc() -> Arc<HashMap<String, Provider>> {
    CACHE.providers_arc().await
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn get_provider(id: &str) -> Option<Provider> {
    CACHE.get_provider(id).await
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn get() -> HashMap<String, Provider> {
    providers_arc().await.as_ref().clone()
}

#[cfg(target_arch = "wasm32")]
pub fn init() {}

#[cfg(not(target_arch = "wasm32"))]
pub fn init() {
    static INIT: Lazy<()> = Lazy::new(|| {});

    Lazy::force(&INIT);
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod models_tests;

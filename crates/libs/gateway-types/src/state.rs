use agent_config::runtime::{Config, MultimodalConfig};
use memory_types::memory::Memory;
use observer_types::Observer;
use model_types::Provider;
use gateway_pairing::pairing::PairingGuard;
use tool_types::{Tool, ToolSpec};
use channel_qq::QQChannel;
use parking_lot::Mutex;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState<SessionEngines, Channels, Hooks> {
    pub config: Arc<Mutex<Config>>,

    pub provider: Arc<dyn Provider>,

    pub model: String,

    pub temperature: f64,

    pub mem: Arc<dyn Memory>,

    pub auto_save: bool,

    pub pairing: Arc<PairingGuard>,

    pub trust_forwarded_headers: bool,

    pub rate_limiter: Arc<super::GatewayRateLimiter>,

    pub idempotency_store: Arc<super::IdempotencyStore>,

    pub channels: Arc<Mutex<Channels>>,

    pub observer: Arc<dyn Observer>,

    pub tools_registry: Arc<Vec<ToolSpec>>,

    pub tools_registry_exec: Arc<Vec<Box<dyn Tool>>>,

    pub multimodal: MultimodalConfig,

    pub max_iterations: usize,

    pub event_tx: tokio::sync::broadcast::Sender<serde_json::Value>,

    pub session_query_engines: SessionEngines,

    pub hook_runtime: Option<Hooks>,
}

#[derive(Clone)]
pub struct GatewayChannels<Runtimes> {
    pub webhook_disabled: bool,
    pub runtimes: Runtimes,
    pub webhook_secret_hash: Option<Arc<str>>,

    pub qq: Option<Arc<QQChannel>>,

    pub qq_webhook_enabled: bool,
}

impl<Runtimes: Default> Default for GatewayChannels<Runtimes> {
    fn default() -> Self {
        Self {
            webhook_disabled: false,
            runtimes: Runtimes::default(),
            webhook_secret_hash: None,
            qq: None,
            qq_webhook_enabled: false,
        }
    }
}

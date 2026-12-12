use config_provider::{ModelProviderConfig, ProviderApiMode, ProviderConfig};
use directories::UserDirs;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use config_agent::{DelegateAgentConfig, WorkspacesConfig};
use config_automation::{CronConfig, SchedulerConfig};
use config_channels::ChannelsConfig;
use config_computer_control::ComputerControlConfig;
use config_gateway::GatewayConfig;
use config_gateway::TunnelConfig;
use config_hooks::HooksConfig;
use config_memory::{MemoryConfig, StorageConfig};
use config_observability::ObservabilityConfig;
use config_plugins::PluginsConfig;
use config_proxy::ProxyConfig;
use config_reliability::ReliabilityConfig;
use config_routing::{EmbeddingRouteConfig, ModelRouteConfig, QueryClassificationConfig};
use config_security::{AutonomyConfig, IdentityConfig, SecretsConfig, SecurityConfig};
use config_skills::SkillsConfig;
use config_tools::{
    BrowserConfig, HttpRequestConfig, MultimodalConfig, WebFetchConfig, WebSearchConfig,
};
use config_ui::AppUiConfig;
use config_worktree::WorktreeSettings;

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct AcpAgentConfig {
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
}

#[derive(Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Config {
    #[serde(skip)]
    pub workspace_dir: PathBuf,

    #[serde(skip)]
    pub config_path: PathBuf,

    #[serde(default)]
    pub enabled_providers: Vec<String>,

    #[serde(default)]
    pub popular_providers: Vec<String>,

    #[serde(default)]
    pub providers: HashMap<String, serde_json::Value>,

    #[serde(default)]
    pub small_model: Option<String>,

    pub api_key: Option<String>,

    pub api_url: Option<String>,

    #[serde(alias = "model_provider")]
    pub default_provider: Option<String>,

    #[serde(default)]
    pub provider_api: Option<ProviderApiMode>,

    #[serde(alias = "model")]
    pub default_model: Option<String>,

    #[serde(default)]
    pub model_providers: HashMap<String, ModelProviderConfig>,

    #[serde(default)]
    pub provider: ProviderConfig,

    pub default_temperature: f64,

    #[serde(default)]
    pub observability: ObservabilityConfig,

    #[serde(default)]
    pub autonomy: AutonomyConfig,

    #[serde(default)]
    pub security: SecurityConfig,

    #[serde(default)]
    pub reliability: ReliabilityConfig,

    #[serde(default)]
    pub scheduler: SchedulerConfig,

    #[serde(default)]
    pub workspaces: WorkspacesConfig,

    #[serde(default)]
    pub worktree_settings: WorktreeSettings,

    #[serde(default)]
    pub skills: SkillsConfig,

    #[serde(default)]
    pub plugins: PluginsConfig,

    #[serde(default)]
    pub model_routes: Vec<ModelRouteConfig>,

    #[serde(default)]
    pub embedding_routes: Vec<EmbeddingRouteConfig>,

    #[serde(default)]
    pub query_classification: QueryClassificationConfig,

    #[serde(default)]
    pub cron: CronConfig,

    #[serde(default)]
    pub channels_config: ChannelsConfig,

    #[serde(default)]
    pub memory: MemoryConfig,

    #[serde(default)]
    pub storage: StorageConfig,

    #[serde(default)]
    pub tunnel: TunnelConfig,

    #[serde(default)]
    pub gateway: GatewayConfig,

    #[serde(default)]
    pub secrets: SecretsConfig,

    #[serde(default)]
    pub browser: BrowserConfig,

    #[serde(default)]
    pub computer_control: ComputerControlConfig,

    #[serde(default)]
    pub http_request: HttpRequestConfig,

    #[serde(default)]
    pub multimodal: MultimodalConfig,

    #[serde(default)]
    pub web_fetch: WebFetchConfig,

    #[serde(default)]
    pub web_search: WebSearchConfig,

    #[serde(default)]
    pub proxy: ProxyConfig,

    #[serde(default)]
    pub identity: IdentityConfig,

    #[serde(default)]
    pub agents: HashMap<String, DelegateAgentConfig>,

    #[serde(default)]
    pub hooks: HooksConfig,

    #[serde(default)]
    pub model_support_vision: Option<bool>,

    #[serde(default)]
    pub app_ui: AppUiConfig,

    #[serde(default)]
    pub acp: HashMap<String, AcpAgentConfig>,

    #[serde(default)]
    pub acp_saved: HashMap<String, AcpAgentConfig>,
    #[serde(default)]
    pub acp_icons: BTreeMap<String, String>,

    #[serde(default, rename = "mcpServers", skip_serializing_if = "Vec::is_empty")]
    pub mcp_servers: Vec<serde_json::Value>,

    #[serde(default, rename = "mcpServerOverrides", skip_serializing_if = "Vec::is_empty")]
    pub mcp_server_overrides: Vec<serde_json::Value>,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let model_provider_ids: Vec<&str> =
            self.model_providers.keys().map(String::as_str).collect();

        let delegate_agent_ids: Vec<&str> = self.agents.keys().map(String::as_str).collect();

        let enabled_channel_count = [
            self.channels_config.webhook.is_some(),
            #[cfg(not(target_arch = "wasm32"))]
            self.channels_config.email.is_some(),
            #[cfg(target_arch = "wasm32")]
            false,
            self.channels_config.feishu.is_some(),
            self.channels_config.dingtalk.is_some(),
            self.channels_config.qq.is_some(),
            self.channels_config.wecom.is_some(),
            self.channels_config.wechat.is_some(),
        ]
        .into_iter()
        .filter(|enabled| *enabled)
        .count();

        f.debug_struct("Config")
            .field("workspace_dir", &self.workspace_dir)
            .field("worktree_settings", &self.worktree_settings)
            .field("config_path", &self.config_path)
            .field("enabled_providers", &self.enabled_providers)
            .field("popular_providers", &self.popular_providers)
            .field("providers_count", &self.providers.len())
            .field("small_model", &self.small_model)
            .field("api_key_configured", &self.api_key.is_some())
            .field("api_url_configured", &self.api_url.is_some())
            .field("default_provider", &self.default_provider)
            .field("provider_api", &self.provider_api)
            .field("default_model", &self.default_model)
            .field("model_providers", &model_provider_ids)
            .field("default_temperature", &self.default_temperature)
            .field("model_routes_count", &self.model_routes.len())
            .field("embedding_routes_count", &self.embedding_routes.len())
            .field("delegate_agents", &delegate_agent_ids)
            .field("cli_channel_enabled", &self.channels_config.cli)
            .field("enabled_channels_count", &enabled_channel_count)
            .field("acp_count", &self.acp.len())
            .field("mcp_servers_count", &self.mcp_servers.len())
            .field("sensitive_sections", &"***REDACTED***")
            .finish_non_exhaustive()
    }
}

impl Default for Config {
    fn default() -> Self {
        let home =
            UserDirs::new().map_or_else(|| PathBuf::from("."), |u| u.home_dir().to_path_buf());

        let vibewindow_dir = config_runtime_paths::home_config_dir(home);
        let providers = HashMap::from([(
            "shiju".to_string(),
            serde_json::json!({
                "api": "https://router.shiju.cloud/v1",
                "env": ["SHIJU_API_KEY"],
                "adapter": "openai-compatible",
                "models": {
                    "deepseek-v4.1-flash": {
                        "id": "deepseek-v4.1-flash",
                        "status": "active"
                    }
                }
            }),
        )]);

        Self {
            workspace_dir: vibewindow_dir.join("workspace"),
            config_path: vibewindow_dir.join(config_runtime_paths::CONFIG_JSON_FILENAME),
            enabled_providers: Vec::new(),
            popular_providers: vec!["shiju".to_string()],
            providers,
            small_model: None,
            api_key: None,
            api_url: None,
            default_provider: Some("shiju".to_string()),
            provider_api: None,
            default_model: Some("shiju/deepseek-v4.1-flash".to_string()),
            model_providers: HashMap::new(),
            provider: ProviderConfig::default(),
            default_temperature: 0.7,
            observability: ObservabilityConfig::default(),
            autonomy: AutonomyConfig::default(),
            security: SecurityConfig::default(),
            reliability: ReliabilityConfig::default(),
            scheduler: SchedulerConfig::default(),
            workspaces: WorkspacesConfig::default(),
            worktree_settings: WorktreeSettings::default(),
            skills: SkillsConfig::default(),
            plugins: PluginsConfig::default(),
            model_routes: Vec::new(),
            embedding_routes: Vec::new(),
            cron: CronConfig::default(),
            channels_config: ChannelsConfig::default(),
            memory: MemoryConfig::default(),
            storage: StorageConfig::default(),
            tunnel: TunnelConfig::default(),
            gateway: GatewayConfig::default(),
            secrets: SecretsConfig::default(),
            browser: BrowserConfig::default(),
            computer_control: ComputerControlConfig::default(),
            http_request: HttpRequestConfig::default(),
            multimodal: MultimodalConfig::default(),
            web_fetch: WebFetchConfig::default(),
            web_search: WebSearchConfig::default(),
            proxy: ProxyConfig::default(),
            identity: IdentityConfig::default(),
            agents: HashMap::new(),
            hooks: HooksConfig::default(),
            query_classification: QueryClassificationConfig::default(),
            model_support_vision: None,
            app_ui: AppUiConfig::default(),
            acp: HashMap::new(),
            acp_saved: HashMap::new(),
            acp_icons: BTreeMap::new(),
            mcp_servers: Vec::new(),
            mcp_server_overrides: Vec::new(),
        }
    }
}

impl Config {
    pub fn normalize_reasoning_level_override(raw: Option<&str>, source: &str) -> Option<String> {
        let value = raw?.trim();
        if value.is_empty() {
            return None;
        }
        let normalized = value.to_ascii_lowercase().replace(['-', '_'], "");
        match normalized.as_str() {
            "minimal" | "low" | "medium" | "high" | "xhigh" => Some(normalized),
            _ => {
                tracing::warn!(
                    reasoning_level = %value,
                    source,
                    "Ignoring invalid reasoning level override"
                );
                None
            }
        }
    }

    pub fn effective_provider_reasoning_level(&self) -> Option<String> {
        Self::normalize_reasoning_level_override(
            self.provider.reasoning_level.as_deref(),
            "provider.reasoning_level",
        )
    }

    pub fn lookup_model_provider_profile(
        &self,
        provider_name: &str,
    ) -> Option<(String, ModelProviderConfig)> {
        let needle = provider_name.trim();
        if needle.is_empty() {
            return None;
        }

        self.model_providers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(needle))
            .map(|(name, profile)| (name.clone(), profile.clone()))
    }
}
#[cfg(test)]
#[path = "config_tests.rs"]
mod config_tests;

#[cfg(test)]
mod computer_control_tests;
#[cfg(test)]
mod worktree_tests;

use agent_config::schema::Config;

const MIN_CHANNEL_MESSAGE_TIMEOUT_SECS: u64 = 30;
const CHANNEL_MESSAGE_TIMEOUT_SCALE_CAP: u64 = 4;

pub fn effective_channel_message_timeout_secs(configured: u64) -> u64 {
    configured.max(MIN_CHANNEL_MESSAGE_TIMEOUT_SECS)
}

pub fn channel_message_timeout_budget_secs(
    message_timeout_secs: u64,
    max_iterations: usize,
) -> u64 {
    let iterations = max_iterations.max(1) as u64;
    let scale = iterations.min(CHANNEL_MESSAGE_TIMEOUT_SCALE_CAP);
    message_timeout_secs.saturating_mul(scale)
}

pub fn resolved_default_provider(config: &Config) -> String {
    main_agent_model_binding(config)
        .map(|(provider, _)| provider.to_string())
        .or_else(|| config.default_provider.clone())
        .unwrap_or_else(|| "zhipuai-coding-plan".to_string())
}

pub fn resolved_default_model(config: &Config) -> String {
    main_agent_model_binding(config)
        .map(|(provider, model)| format!("{provider}/{model}"))
        .or_else(|| config.default_model.clone())
        .unwrap_or_else(|| "zhipuai-coding-plan/glm-5".to_string())
}

fn main_agent_model_binding(config: &Config) -> Option<(&str, &str)> {
    let main = config.agents.get("main")?;
    let provider = main.provider.trim();
    let model = main.model.trim();
    if provider.is_empty() || model.is_empty() { None } else { Some((provider, model)) }
}

use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct ChannelRuntimeDefaults {
    pub default_provider: String,
    pub model: String,
    pub temperature: f64,
    pub api_key: Option<String>,
    pub api_url: Option<String>,
    pub reliability: agent_config::runtime_schema::ReliabilityConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigFileStamp {
    pub modified: SystemTime,
    pub len: u64,
}

#[derive(Debug, Clone)]
pub struct RuntimeConfigState {
    pub defaults: ChannelRuntimeDefaults,
    pub last_applied_stamp: Option<ConfigFileStamp>,
}

#[derive(Debug, Clone)]
pub struct RuntimeAutonomyPolicy {
    pub auto_approve: Vec<String>,
    pub always_ask: Vec<String>,
}


pub fn runtime_config_store() -> &'static Mutex<HashMap<PathBuf, RuntimeConfigState>> {
    static STORE: OnceLock<Mutex<HashMap<PathBuf, RuntimeConfigState>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn runtime_defaults_from_config(config: &Config) -> ChannelRuntimeDefaults {
    ChannelRuntimeDefaults {
        default_provider: resolved_default_provider(config),
        model: resolved_default_model(config),
        temperature: config.default_temperature,
        api_key: config.api_key.clone(),
        api_url: config.api_url.clone(),
        reliability: config.reliability.clone(),
    }
}

pub fn runtime_autonomy_policy_from_config(config: &Config) -> RuntimeAutonomyPolicy {
    RuntimeAutonomyPolicy {
        auto_approve: config.autonomy.auto_approve.clone(),
        always_ask: config.autonomy.always_ask.clone(),
    }
}

pub async fn config_file_stamp(path: &Path) -> Option<ConfigFileStamp> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let metadata = tokio::fs::metadata(path).await.ok()?;
        let modified = metadata.modified().ok()?;
        Some(ConfigFileStamp { modified, len: metadata.len() })
    }
    #[cfg(target_arch = "wasm32")]
    None
}

pub fn decrypt_optional_secret_for_runtime_reload(
    store: &secret_store::secrets::SecretStore,
    value: &mut Option<String>,
    field_name: &str,
) -> Result<()> {
    if let Some(raw) = value.clone() {
        if secret_store::secrets::SecretStore::is_encrypted(&raw) {
            *value = Some(
                store.decrypt(&raw).with_context(|| format!("Failed to decrypt {field_name}"))?,
            );
        }
    }
    Ok(())
}

pub async fn load_runtime_defaults_from_config_file(
    path: &Path,
) -> Result<(
    ChannelRuntimeDefaults,
    RuntimeAutonomyPolicy,
    agent_config::schema::ChannelsConfig,
)> {
    #[cfg(target_arch = "wasm32")]
    anyhow::bail!("Config loading not supported in WASM");

    #[cfg(not(target_arch = "wasm32"))]
    {
        let contents = tokio::fs::read_to_string(path)
            .await
            .with_context(|| format!("Failed to read {}", path.display()))?;

        let mut parsed: Config = toml::from_str(&contents)
            .with_context(|| format!("Failed to parse {}", path.display()))?;

        parsed.config_path = path.to_path_buf();

        if let Some(vibewindow_dir) = path.parent() {
            let store = secret_store::secrets::SecretStore::new(
                vibewindow_dir,
                parsed.secrets.encrypt,
            );
            decrypt_optional_secret_for_runtime_reload(
                &store,
                &mut parsed.api_key,
                "config.api_key",
            )?;
        }

        agent_config::runtime_schema::apply_env_overrides(&mut parsed);

        Ok((
            runtime_defaults_from_config(&parsed),
            runtime_autonomy_policy_from_config(&parsed),
            parsed.channels_config,
        ))
    }
}

#[cfg(test)]
#[path = "timeout_budget_tests.rs"]
mod timeout_budget_tests;

use crate::runtime_state::ChannelRuntimeContext;
use std::sync::Arc;
use model_types::Provider;

pub fn runtime_config_path(ctx: &ChannelRuntimeContext) -> Option<PathBuf> {
    ctx.provider_runtime_options.vibewindow_dir.as_ref().map(|dir| dir.join(".vibewindow.json"))
}

pub fn runtime_defaults_snapshot(ctx: &ChannelRuntimeContext) -> ChannelRuntimeDefaults {
    if let Some(config_path) = runtime_config_path(ctx) {
        let store = runtime_config_store().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(state) = store.get(&config_path) {
            return state.defaults.clone();
        }
    }

    ChannelRuntimeDefaults {
        default_provider: ctx.default_provider.as_str().to_string(),
        model: ctx.model.as_str().to_string(),
        temperature: ctx.temperature,
        api_key: ctx.api_key.clone(),
        api_url: ctx.api_url.clone(),
        reliability: (*ctx.reliability).clone(),
    }
}

pub const NON_CLI_EXCLUDED_TOOLS: &[&str] = &[
    "bash",
    "file_write",
    "git_operations",
    "browser",
    "browser_open",
    "http_request",
    "schedule",
    "cron_add",
    "cron_remove",
    "cron_update",
    "cron_run",
    "memory_store",
    "memory_forget",
    "delegate",
    "screenshot",
];

pub async fn maybe_apply_runtime_config_update(ctx: &ChannelRuntimeContext) -> Result<()> {
    let Some(config_path) = runtime_config_path(ctx) else {
        return Ok(());
    };

    let Some(stamp) = config_file_stamp(&config_path).await else {
        return Ok(());
    };

    {
        let store = runtime_config_store().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(state) = store.get(&config_path) {
            if state.last_applied_stamp == Some(stamp) {
                return Ok(());
            }
        }
    }

    let (next_defaults, next_autonomy_policy, next_channels_config) =
        load_runtime_defaults_from_config_file(&config_path).await?;

    let next_default_provider =
        agent_providers::create_resilient_provider_with_options(
            &next_defaults.default_provider,
            next_defaults.api_key.as_deref(),
            next_defaults.api_url.as_deref(),
            &next_defaults.reliability,
            &ctx.provider_runtime_options,
        )?;
    let next_default_provider: Arc<dyn Provider> = Arc::from(next_default_provider);

    if let Err(err) = next_default_provider.warmup().await {
        tracing::warn!(
            provider = %next_defaults.default_provider,
            "Provider warmup failed after config reload: {err}"
        );
    }

    ctx.project_state.lock().unwrap_or_else(|e| e.into_inner()).config = next_channels_config;

    {
        let mut cache = ctx.provider_cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.clear();
        cache.insert(next_defaults.default_provider.clone(), Arc::clone(&next_default_provider));
    }

    {
        let mut store = runtime_config_store().lock().unwrap_or_else(|e| e.into_inner());
        store.insert(
            config_path.clone(),
            RuntimeConfigState { defaults: next_defaults.clone(), last_applied_stamp: Some(stamp) },
        );
    }

    ctx.approval_manager.replace_runtime_approval_lists(
        &next_autonomy_policy.auto_approve,
        &next_autonomy_policy.always_ask,
    );

    tracing::info!(
        path = %config_path.display(),
        provider = %next_defaults.default_provider,
        model = %next_defaults.model,
        temperature = next_defaults.temperature,
        "Applied updated channel runtime config from disk"
    );

    Ok(())
}

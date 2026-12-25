use std::collections::HashSet;

use serde_json::Value;

use cli_gateway_transport::gateway::{GatewayUiRuntime, block_on_gateway};
use cli_interaction_model::{
    AcpBackendOption, DelegateAgentOption, PermissionMode, ReasoningEffort, SessionCapabilityMatrix,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSessionCapabilities {
    pub matrix: SessionCapabilityMatrix,
    pub default_model: Option<String>,
    pub warnings: Vec<String>,
}

pub(crate) async fn load_session_capabilities(
    runtime: &GatewayUiRuntime,
) -> LoadedSessionCapabilities {
    let mut matrix = SessionCapabilityMatrix {
        permission_modes: vec![PermissionMode::Default, PermissionMode::Plan],
        ..SessionCapabilityMatrix::default()
    };
    let mut warnings = Vec::new();
    let mut default_model = None;
    let directory = runtime.directory_value();

    let providers = gateway_model_provider::GatewayModelProviderClient::new(
        runtime.client().transport().clone(),
    );
    match providers.provider_list(directory.as_deref()).await {
        Ok(response) => {
            let effective_default = response.default_model;
            let connected = response.connected.into_iter().collect::<HashSet<_>>();
            let mut models = Vec::new();
            let mut supports_reasoning = false;
            for provider in response.all {
                if !connected.contains(provider.id.as_str())
                    && !effective_default.as_deref().is_some_and(|model| {
                        model
                            .split_once('/')
                            .is_some_and(|(provider_id, _)| provider_id == provider.id)
                    })
                {
                    continue;
                }
                let mut provider_models = provider.models.into_values().collect::<Vec<_>>();
                provider_models.sort_by(|left, right| left.id.cmp(&right.id));
                for model in provider_models.into_iter().filter(|model| model.status == "active") {
                    supports_reasoning |= model.capabilities.reasoning;
                    let qualified = format!("{}/{}", provider.id, model.id);
                    matrix.model_efforts.insert(qualified.clone(), model_efforts(&model));
                    models.push(qualified);
                }
            }
            models.sort();
            models.dedup();
            matrix.models = models;
            default_model = effective_default;
            matrix.supports_thinking = supports_reasoning;
            if matrix.models.is_empty() {
                warnings.push("Gateway 未返回已连接 provider 的可选模型".to_string());
            }
        }
        Err(error) => warnings.push(format!("加载 Gateway provider 能力失败：{error}")),
    }

    match gateway_config::GatewayConfigClient::new(runtime.client().transport().clone())
        .config_get(directory.as_deref())
        .await
    {
        Ok(config) => {
            let (delegate_agents, agent_descriptions) = configured_delegate_agents(&config);
            matrix.delegate_agents = delegate_agents;
            matrix.agent_descriptions = agent_descriptions;
            matrix.acp_backend_by_agent = matrix
                .delegate_agents
                .iter()
                .filter_map(|agent| {
                    let key = agent.key.as_ref()?;
                    let configured_backend = config
                        .get("agents")
                        .and_then(|agents| agents.get(key))
                        .and_then(|entry| entry.get("runtime"))
                        .filter(|runtime| {
                            runtime.get("kind").and_then(Value::as_str) == Some("acp")
                        })
                        .and_then(|runtime| runtime.get("backend"))
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    let backend = configured_backend.or_else(|| {
                        acp_agent_registry::agent_registry::built_in_backend_for_profile(key)
                            .map(str::to_owned)
                    })?;
                    Some((key.clone(), backend))
                })
                .collect();
            if config_allows_dangerous_access(&config) {
                matrix.permission_modes.push(PermissionMode::Bypass);
            }
        }
        Err(error) => warnings.push(format!("加载 Gateway 会话配置失败：{error}")),
    }

    match runtime.enabled_acp_backend_keys().await {
        Ok(keys) => {
            matrix.acp_backends.extend(
                keys.into_iter().filter(|key| key != acp_agent_registry::EMPLOYEE_ACP_BACKEND).map(
                    |key| {
                        let label =
                            acp_agent_registry::agent_registry::built_in_agent_display_name(
                                key.as_str(),
                            )
                            .unwrap_or(key.as_str())
                            .to_string();
                        AcpBackendOption { label, key: Some(key) }
                    },
                ),
            );
        }
        Err(error) => warnings.push(format!("加载 Gateway ACP 能力失败：{error}")),
    }

    LoadedSessionCapabilities { matrix, default_model, warnings }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_session_capabilities_blocking(runtime: &GatewayUiRuntime) -> LoadedSessionCapabilities {
    match block_on_gateway(async { Ok(load_session_capabilities(runtime).await) }) {
        Ok(loaded) => loaded,
        Err(error) => LoadedSessionCapabilities {
            matrix: SessionCapabilityMatrix::default(),
            default_model: None,
            warnings: vec![format!("加载 Gateway 会话能力失败：{error}")],
        },
    }
}

fn configured_delegate_agents(
    config: &Value,
) -> (Vec<DelegateAgentOption>, std::collections::HashMap<String, String>) {
    let configured = config.get("agents").and_then(Value::as_object);
    let main_override = configured.and_then(|entries| entries.get("main"));
    let main_label = main_override
        .and_then(|value| value.get("label"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "主代理")
        .unwrap_or("main");
    let mut agents = vec![DelegateAgentOption { key: None, label: main_label.to_string() }];
    let mut descriptions = std::collections::HashMap::new();
    if let Some(spec) = config_agent::builtin_agent_spec("main") {
        let desc = main_override
            .and_then(|value| value.get("description"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(spec.description);
        descriptions.insert("main".to_string(), desc.to_string());
    }

    for spec in &config_agent::BUILTIN_AGENT_SPECS {
        if spec.key == "main" || spec.mode == "subagent" {
            continue;
        }
        let override_value = configured.and_then(|entries| entries.get(spec.key));
        let enabled = override_value
            .and_then(|value| value.get("enabled"))
            .and_then(Value::as_bool)
            .unwrap_or(spec.default_enabled);
        let hidden = override_value
            .and_then(|value| value.get("hidden"))
            .and_then(Value::as_bool)
            .unwrap_or(spec.hidden);
        if !enabled || hidden {
            continue;
        }
        let label = override_value
            .and_then(|value| value.get("label"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(spec.label);
        let desc = override_value
            .and_then(|value| value.get("description"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(spec.description);
        agents.push(DelegateAgentOption {
            key: Some(spec.key.to_string()),
            label: label.to_string(),
        });
        if !desc.is_empty() {
            descriptions.insert(spec.key.to_string(), desc.to_string());
        }
    }

    let Some(configured) = configured else {
        return (agents, descriptions);
    };
    let mut entries = configured.iter().collect::<Vec<_>>();
    entries.sort_by_key(|(name, _)| *name);
    for (key, value) in entries {
        if key == "main"
            || key == "general"
            || key == acp_agent_registry::EMPLOYEE_ACP_PROFILE
            || config_agent::is_retired_builtin_agent_key(key)
            || config_agent::builtin_agent_spec(key).is_some()
        {
            continue;
        }
        if value.get("enabled").and_then(Value::as_bool) == Some(false)
            || value.get("hidden").and_then(Value::as_bool) == Some(true)
            || value.get("mode").and_then(Value::as_str) == Some("subagent")
        {
            continue;
        }
        let label = value
            .get("label")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(key);
        agents.push(DelegateAgentOption { key: Some(key.clone()), label: label.to_string() });
        if let Some(desc) = value
            .get("description")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            descriptions.insert(key.clone(), desc.to_string());
        }
    }
    (agents, descriptions)
}

fn config_allows_dangerous_access(config: &Value) -> bool {
    let autonomy = config.get("autonomy");
    autonomy
        .and_then(|value| value.get("level"))
        .and_then(Value::as_str)
        .is_some_and(|level| level.eq_ignore_ascii_case("full"))
        && autonomy.and_then(|value| value.get("workspace_only")).and_then(Value::as_bool)
            == Some(false)
}

fn model_efforts(model: &model_types::Model) -> Vec<ReasoningEffort> {
    let mut efforts = vec![ReasoningEffort::Auto];
    if model.capabilities.reasoning {
        for level in model_reasoning::reasoning_levels(
            &model.api.id,
            &model.api.adapter,
            &model.provider_id,
            &model.api.url,
            model.capabilities.reasoning_options.as_deref(),
        ) {
            let effort = match level.as_str() {
                "none" => ReasoningEffort::None,
                "minimal" => ReasoningEffort::Minimal,
                "low" => ReasoningEffort::Low,
                "medium" => ReasoningEffort::Medium,
                "high" => ReasoningEffort::High,
                "xhigh" => ReasoningEffort::XHigh,
                "max" => ReasoningEffort::Max,
                _ => continue,
            };
            efforts.push(effort);
        }
    }
    efforts
}

#[cfg(test)]
#[path = "capabilities_tests.rs"]
mod tests;

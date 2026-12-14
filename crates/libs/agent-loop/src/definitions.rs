#[async_trait::async_trait]
pub trait DefinitionHost: Send + Sync {
    async fn agent_configs() -> Result<HashMap<String, DelegateAgentConfig>, String>;
    async fn app_config() -> Result<Value, String>;
    async fn skill_dirs() -> Vec<String>;
    fn data_dir() -> PathBuf;
}

use permission_runtime::next as permission_next;
use permission_runtime::next::Ruleset;
use agent_provider::provider;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use config_agent::DelegateAgentConfig;

const PROMPT_GENERATE: &str = include_str!("definition_generate.txt");

const PROMPT_EXPLORE: &str = agent_loop::prompt::PROMPT_EXPLORE;

const PROMPT_RESEARCHER: &str = agent_loop::prompt::PROMPT_RESEARCHER;

const PROMPT_CODER: &str = agent_loop::prompt::PROMPT_CODER;

const PROMPT_REVIEWER: &str = agent_loop::prompt::PROMPT_REVIEWER;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    pub key: String,
    #[serde(flatten)]
    pub definition: DelegateAgentConfig,
}

#[derive(Debug, Clone)]
struct ResolvedAgentDefinition {
    definition: DelegateAgentConfig,
    permission: Ruleset,
}

pub async fn get<H: DefinitionHost>(name: &str) -> Option<DelegateAgentConfig> {
    load_state::<H>().await.ok()?.agents.get(name).map(|agent| agent.definition.clone())
}

pub async fn default_agent<H: DefinitionHost>() -> Result<String, String> {
    let state = load_state::<H>().await?;
    choose_default_agent(&state)
}

pub async fn list<H: DefinitionHost>() -> Vec<Info> {
    let state = match load_state::<H>().await {
        Ok(state) => state,
        Err(error) => {
            tracing::error!(%error, "failed to load agent definitions");
            return Vec::new();
        }
    };
    let mut out = state
        .agents
        .iter()
        .map(|(key, agent)| Info { key: key.clone(), definition: agent.definition.clone() })
        .collect::<Vec<_>>();

    let preferred = state.default_agent.as_deref().unwrap_or("main").to_string();

    out.sort_by(|a, b| {
        let a0 = a.key == preferred;
        let b0 = b.key == preferred;
        b0.cmp(&a0).then_with(|| a.key.cmp(&b.key))
    });
    out
}

#[derive(Debug, Default)]
struct State {
    agents: HashMap<String, ResolvedAgentDefinition>,

    default_agent: Option<String>,
}

pub fn init() {}

fn is_primary_visible(agent: &DelegateAgentConfig) -> bool {
    agent.mode != "subagent" && !agent.hidden
}

fn choose_default_agent(state: &State) -> Result<String, String> {
    if let Some(name) = state.default_agent.as_deref() {
        let Some(agent) = state.agents.get(name) else {
            return Err(format!("default agent \"{}\" not found", name));
        };
        if agent.definition.mode == "subagent" {
            return Err(format!("default agent \"{}\" is a subagent", name));
        }
        if agent.definition.hidden {
            return Err(format!("default agent \"{}\" is hidden", name));
        }
        return Ok(name.to_string());
    }

    {
        let key = "main";
        if let Some(agent) = state.agents.get(key)
            && is_primary_visible(&agent.definition) {
                return Ok(key.to_string());
            }
    }

    let mut candidates = state
        .agents
        .iter()
        .filter(|(_, agent)| is_primary_visible(&agent.definition))
        .map(|(key, _)| key.clone())
        .collect::<Vec<_>>();
    candidates.sort();
    candidates.into_iter().next().ok_or_else(|| "no primary visible agent found".to_string())
}

pub fn generate_prompt() -> &'static str {
    PROMPT_GENERATE
}

fn truncate_glob(data: &std::path::Path) -> String {
    data.join("tool-output").join("*").to_string_lossy().to_string()
}

fn normalize_agent_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "primary" => "primary".to_string(),
        "subagent" | "sub_agent" | "sub-agent" => "subagent".to_string(),
        _ => "all".to_string(),
    }
}

pub async fn permission_rules<H: DefinitionHost>(name: &str) -> Option<Ruleset> {
    load_state_with_disabled::<H>().await.ok()?.agents.get(name).map(|agent| agent.permission.clone())
}

pub async fn native_permission_ceiling<H: DefinitionHost>(name: &str) -> Result<Ruleset, String> {
    if name != "main" {
        return permission_rules::<H>(name)
            .await
            .ok_or_else(|| format!("agent permission policy unavailable: {name}"));
    }
    let config = H::app_config().await?;
    Ok(permission_next::merge(&[
        permission_next::from_config(&serde_json::json!({"*":"allow"})),
        permission_next::from_config(config.get("permission").unwrap_or(&Value::Null)),
    ]))
}

use agent_config::catalog::load_agent_configs;

pub fn resolve_model_ref(
    config: &DelegateAgentConfig,
) -> Option<message_types::ModelRef> {
    let provider_id = config.provider.trim();
    let model_id = config.model.trim();
    if !provider_id.is_empty() && !model_id.is_empty() {
        return Some(message_types::ModelRef {
            provider_id: provider_id.to_string(),
            model_id: model_id.to_string(),
        });
    }

    let combined = model_id;
    if combined.is_empty() || !combined.contains('/') {
        return None;
    }

    let parsed = provider::parse_model(combined);
    Some(message_types::ModelRef {
        provider_id: parsed.provider_id,
        model_id: parsed.model_id,
    })
}

fn build_resolved_agent(
    key: &str,
    mut config: DelegateAgentConfig,
    defaults: &Ruleset,
    user: &Ruleset,
) -> ResolvedAgentDefinition {
    config.mode = normalize_agent_mode(&config.mode);
    if config.system_prompt.is_none() {
        config.system_prompt = match key {
            "researcher" => Some(PROMPT_RESEARCHER.to_string()),
            "coder" => Some(PROMPT_CODER.to_string()),
            "reviewer" => Some(PROMPT_REVIEWER.to_string()),
            "explore" => Some(PROMPT_EXPLORE.to_string()),
            _ => None,
        };
    }

    let default_skills = match &config.defaults.skills {
        config_agent_profile::AgentDefault::Fixed(ids) => ids,
        config_agent_profile::AgentDefault::Inherit => &config.allowed_skills,
    };
    let selected_skills = default_skills
        .iter()
        .map(|name| permission_next::Rule {
            permission: "skill".to_string(),
            pattern: name.clone(),
            action: permission_next::Action::Allow,
        })
        .collect::<Ruleset>();

    ResolvedAgentDefinition {
        permission: permission_next::merge(&[
            defaults.clone(),
            permission_next::from_config(&config.permission),
            selected_skills,
            user.clone(),
        ]),
        definition: config,
    }
}

#[cfg(test)]
fn merge_json_value(target: &mut Value, source: &Value) {
    match (target, source) {
        (Value::Object(target), Value::Object(source)) => {
            for (key, source_value) in source {
                match target.get_mut(key) {
                    Some(target_value) => merge_json_value(target_value, source_value),
                    None => {
                        target.insert(key.clone(), source_value.clone());
                    }
                }
            }
        }
        (target, source) => *target = source.clone(),
    }
}

async fn load_state<H: DefinitionHost>() -> Result<State, String> {
    let mut state = load_state_with_disabled::<H>().await?;
    state.agents.retain(|_, agent| agent.definition.enabled);
    Ok(state)
}

async fn load_state_with_disabled<H: DefinitionHost>() -> Result<State, String> {
    let agents = H::agent_configs().await?;
    let mut cfg = H::app_config().await?;
    cfg["agents"] = serde_json::to_value(agents).map_err(|error| error.to_string())?;
    let configured_agents = load_agent_configs(&cfg);

    let user = permission_next::from_config(cfg.get("permission").unwrap_or(&Value::Null));

    let skill_dirs = H::skill_dirs().await;

    let mut external_directory = Map::new();
    external_directory.insert("*".to_string(), Value::String("ask".to_string()));
    external_directory.insert(truncate_glob(&H::data_dir()), Value::String("allow".to_string()));
    for dir in skill_dirs {
        let pat = PathBuf::from(dir).join("*").to_string_lossy().to_string();
        external_directory.insert(pat, Value::String("allow".to_string()));
    }

    let defaults = permission_next::from_config(&json!({
        "*": "allow",
        "doom_loop": "ask",
        "external_directory": external_directory,
        "question": "deny",
        "AskUserQuestion": "deny",
        "read": {
            "*": "allow",
            "*.env": "ask",
            "*.env.*": "ask",
            "*.env.example": "allow"
        }
    }));

    let mut agents: HashMap<String, ResolvedAgentDefinition> = HashMap::new();

    for (key, config) in configured_agents {
        agents.insert(key.clone(), build_resolved_agent(&key, config, &defaults, &user));
    }

    let trunc = truncate_glob(&H::data_dir());
    for agent in agents.values_mut() {
        let explicit = agent.permission.iter().any(|r| {
            r.permission == "external_directory"
                && r.action == permission_next::Action::Deny
                && r.pattern == trunc
        });
        if explicit {
            continue;
        }
        agent.permission.push(permission_next::Rule {
            permission: "external_directory".to_string(),
            pattern: trunc.clone(),
            action: permission_next::Action::Allow,
        });
    }

    let default_agent = cfg.get("default_agent").and_then(Value::as_str).map(|s| s.to_string());

    Ok(State { agents, default_agent })
}

#[cfg(test)]
#[path = "tests/agent_facade_host.rs"]
mod tests;

use super::types::{
    IntegrationCredentialsField, IntegrationSettingsEntry, IntegrationSettingsPayload,
};
use agent_config::runtime::Config;
use agent_config::runtime_schema::validate_config;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy)]
pub struct DashboardAiIntegrationSpec {
    pub id: &'static str,
    pub integration_name: &'static str,
    pub provider_id: &'static str,
    pub requires_api_key: bool,
    pub supports_api_url: bool,
    pub model_options: &'static [&'static str],
}

pub const DASHBOARD_AI_INTEGRATION_SPECS: &[DashboardAiIntegrationSpec] = &[
    DashboardAiIntegrationSpec {
        id: "openrouter",
        integration_name: "OpenRouter",
        provider_id: "openrouter",
        requires_api_key: true,
        supports_api_url: false,
        model_options: &["anthropic/claude-sonnet-4-6", "openai/gpt-5.2", "google/gemini-3.1-pro"],
    },
    DashboardAiIntegrationSpec {
        id: "anthropic",
        integration_name: "Anthropic",
        provider_id: "anthropic",
        requires_api_key: true,
        supports_api_url: false,
        model_options: &["claude-sonnet-4-6", "claude-opus-4-6"],
    },
    DashboardAiIntegrationSpec {
        id: "openai",
        integration_name: "OpenAI",
        provider_id: "openai",
        requires_api_key: true,
        supports_api_url: false,
        model_options: &["gpt-5.2", "gpt-5.2-codex", "gpt-4o"],
    },
    DashboardAiIntegrationSpec {
        id: "google",
        integration_name: "Google",
        provider_id: "gemini",
        requires_api_key: true,
        supports_api_url: false,
        model_options: &["google/gemini-3.1-pro", "google/gemini-3-flash"],
    },
    DashboardAiIntegrationSpec {
        id: "deepseek",
        integration_name: "DeepSeek",
        provider_id: "deepseek",
        requires_api_key: true,
        supports_api_url: false,
        model_options: &["deepseek/deepseek-reasoner", "deepseek/deepseek-chat"],
    },
    DashboardAiIntegrationSpec {
        id: "xai",
        integration_name: "xAI",
        provider_id: "xai",
        requires_api_key: true,
        supports_api_url: false,
        model_options: &["x-ai/grok-4", "x-ai/grok-3"],
    },
    DashboardAiIntegrationSpec {
        id: "mistral",
        integration_name: "Mistral",
        provider_id: "mistral",
        requires_api_key: true,
        supports_api_url: false,
        model_options: &["mistral-large-latest", "codestral-latest"],
    },
    DashboardAiIntegrationSpec {
        id: "ollama",
        integration_name: "Ollama",
        provider_id: "ollama",
        requires_api_key: false,
        supports_api_url: true,
        model_options: &["llama3.2", "qwen2.5-coder:7b", "phi4"],
    },
    DashboardAiIntegrationSpec {
        id: "perplexity",
        integration_name: "Perplexity",
        provider_id: "perplexity",
        requires_api_key: true,
        supports_api_url: false,
        model_options: &["sonar-pro", "sonar-reasoning-pro", "sonar"],
    },
    DashboardAiIntegrationSpec {
        id: "venice",
        integration_name: "Venice",
        provider_id: "venice",
        requires_api_key: true,
        supports_api_url: false,
        model_options: &["zai-org-glm-5", "venice-uncensored"],
    },
    DashboardAiIntegrationSpec {
        id: "vercel",
        integration_name: "Vercel AI",
        provider_id: "vercel",
        requires_api_key: true,
        supports_api_url: false,
        model_options: &["openai/gpt-5.2", "anthropic/claude-sonnet-4-6", "google/gemini-3.1-pro"],
    },
    DashboardAiIntegrationSpec {
        id: "cloudflare",
        integration_name: "Cloudflare AI",
        provider_id: "cloudflare",
        requires_api_key: true,
        supports_api_url: false,
        model_options: &["@cf/meta/llama-3.3-70b-instruct-fp8-fast", "@cf/qwen/qwen3-32b"],
    },
];

pub fn find_dashboard_spec(id: &str) -> Option<&'static DashboardAiIntegrationSpec> {
    DASHBOARD_AI_INTEGRATION_SPECS.iter().find(|spec| spec.id.eq_ignore_ascii_case(id))
}

fn provider_alias_matches(spec: &DashboardAiIntegrationSpec, provider: &str) -> bool {
    let normalized = provider.trim().to_ascii_lowercase();

    match spec.id {
        "google" => matches!(normalized.as_str(), "google" | "google-gemini" | "gemini"),
        "xai" => matches!(normalized.as_str(), "xai" | "grok"),
        "vercel" => matches!(normalized.as_str(), "vercel" | "vercel-ai"),
        "cloudflare" => matches!(normalized.as_str(), "cloudflare" | "cloudflare-ai"),
        _ => normalized == spec.provider_id,
    }
}

fn is_spec_active(config: &Config, spec: &DashboardAiIntegrationSpec) -> bool {
    config
        .default_provider
        .as_deref()
        .is_some_and(|provider| provider_alias_matches(spec, provider))
}

fn has_non_empty(value: Option<&str>) -> bool {
    value.is_some_and(|candidate| !candidate.trim().is_empty())
}

pub fn config_revision(config: &Config) -> String {
    let serialized = toml::to_string(config).unwrap_or_default();
    let digest = Sha256::digest(serialized.as_bytes());
    hex::encode(digest)
}

fn active_dashboard_provider_id(config: &Config) -> Option<String> {
    DASHBOARD_AI_INTEGRATION_SPECS.iter().find_map(|spec| {
        if is_spec_active(config, spec) { Some(spec.id.to_string()) } else { None }
    })
}

pub fn build_integration_settings_payload(config: &Config) -> IntegrationSettingsPayload {
    let all_integrations = agent_integrations::registry::all_integrations();
    let mut entries = Vec::new();

    for spec in DASHBOARD_AI_INTEGRATION_SPECS {
        let registry_entry = all_integrations
            .iter()
            .find(|entry| entry.name == spec.integration_name)
            .expect("dashboard AI integration spec missing from registry");

        let status = (registry_entry.status_fn)(config);

        let is_active_provider = is_spec_active(config, spec);

        let has_key = has_non_empty(config.api_key.as_deref());

        let has_model = is_active_provider && has_non_empty(config.default_model.as_deref());

        let has_api_url = is_active_provider && has_non_empty(config.api_url.as_deref());

        let mut fields = vec![
            IntegrationCredentialsField {
                key: "api_key".to_string(),
                label: "API Key".to_string(),
                required: spec.requires_api_key,
                has_value: has_key,
                input_type: "secret",
                options: Vec::new(),
                current_value: None,
                masked_value: has_key.then(|| "••••••••".to_string()),
            },
            IntegrationCredentialsField {
                key: "default_model".to_string(),
                label: "Default Model".to_string(),
                required: false,
                has_value: has_model,
                input_type: "select",
                options: spec.model_options.iter().map(|value| (*value).to_string()).collect(),
                current_value: if is_active_provider {
                    config
                        .default_model
                        .as_deref()
                        .filter(|value| !value.trim().is_empty())
                        .map(std::string::ToString::to_string)
                } else {
                    None
                },
                masked_value: None,
            },
        ];

        if spec.supports_api_url {
            fields.push(IntegrationCredentialsField {
                key: "api_url".to_string(),
                label: "Base URL".to_string(),
                required: false,
                has_value: has_api_url,
                input_type: "text",
                options: Vec::new(),
                current_value: if is_active_provider {
                    config
                        .api_url
                        .as_deref()
                        .filter(|value| !value.trim().is_empty())
                        .map(std::string::ToString::to_string)
                } else {
                    None
                },
                masked_value: None,
            });
        }

        let configured =
            if spec.requires_api_key { is_active_provider && has_key } else { is_active_provider };

        entries.push(IntegrationSettingsEntry {
            id: spec.id.to_string(),
            name: registry_entry.name.to_string(),
            description: registry_entry.description.to_string(),
            category: registry_entry.category,
            status,
            configured,
            activates_default_provider: true,
            fields,
        });
    }

    IntegrationSettingsPayload {
        revision: config_revision(config),
        active_default_provider_integration_id: active_dashboard_provider_id(config),
        integrations: entries,
    }
}

pub fn apply_integration_credentials_update(
    config: &Config,
    integration_id: &str,
    fields: &BTreeMap<String, String>,
) -> Result<Config, String> {
    let Some(spec) = find_dashboard_spec(integration_id) else {
        return Err(format!("Unknown integration id: {integration_id}"));
    };

    let was_active_provider = is_spec_active(config, spec);

    let mut updated = config.clone();

    for (key, value) in fields {
        let trimmed = value.trim();
        match key.as_str() {
            "api_key" => {
                updated.api_key = if trimmed.is_empty() { None } else { Some(trimmed.to_string()) };
            }
            "default_model" => {
                updated.default_model =
                    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) };
            }
            "api_url" => {
                if !spec.supports_api_url {
                    return Err(format!(
                        "Integration '{}' does not support api_url",
                        spec.integration_name
                    ));
                }
                updated.api_url = if trimmed.is_empty() { None } else { Some(trimmed.to_string()) };
            }
            _ => {
                return Err(format!(
                    "Unsupported field '{key}' for integration '{integration_id}'"
                ));
            }
        }
    }

    updated.default_provider = Some(spec.provider_id.to_string());

    if !fields.contains_key("default_model") && !was_active_provider {
        updated.default_model = spec.model_options.first().map(|value| (*value).to_string());
    }

    if !was_active_provider && (!spec.supports_api_url || !fields.contains_key("api_url")) {
        updated.api_url = None;
    }

    validate_config(&updated).map_err(|err| format!("Invalid integration config update: {err}"))?;

    Ok(updated)
}

#[cfg(test)]
#[path = "integrations_tests.rs"]
mod integrations_tests;

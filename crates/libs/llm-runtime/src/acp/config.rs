use serde_json::Value;
use acp_types::{AcpSessionOptions, AuthPolicy, NonInteractivePermissionPolicy, PermissionMode};
use acp_agent_registry::{DEFAULT_AGENT_NAME, resolve_agent_spec_with_overrides};
use acp_access_policy::session_mode_preference::is_reasoning_config_id;
use acp_cli_model::resolve_compatible_config_id;

use agent_config as config;
use model_types as provider;

use crate::Error;
use super::options::ParsedAcpOptions;
use super::acp_option_error;

pub fn normalize_acp_agent_config(
    acp_agent_name: &str,
    acp_cfg: &config::schema::AcpAgentConfig,
) -> config::schema::AcpAgentConfig {
    let normalized_name = acp_agent_name.trim().to_ascii_lowercase();
    let first_arg = acp_cfg.args.first().map(|value| value.trim()).unwrap_or_default();
    let is_legacy_zed_claude = acp_cfg.command.trim() == "npx"
        && first_arg == "@zed-industries/claude-code-acp@latest"
        && normalized_name == "claude code";

    if !is_legacy_zed_claude {
        return acp_cfg.clone();
    }

    let Some(spec) = acp_agent_registry::resolve_agent_spec(acp_agent_name) else {
        return acp_cfg.clone();
    };

    tracing::warn!(
        target: "vw_agent",
        acp_agent = %acp_agent_name,
        "rewriting legacy Claude Code ACP package to claude-agent-acp compatibility component"
    );

    let mut normalized = to_schema_acp_config(spec);
    normalized.env = acp_cfg.env.clone();
    normalized
}

pub fn build_acp_command_line(acp_cfg: &config::schema::AcpAgentConfig) -> String {
    std::iter::once(acp_cfg.command.trim())
        .chain(
            acp_cfg
                .args
                .iter()
                .map(String::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty()),
        )
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn acp_override_specs(
    cfg: &config::schema::Config,
) -> std::collections::HashMap<String, acp_agent_registry::AgentCommandSpec> {
    cfg.acp
        .iter()
        .map(|(name, spec)| {
            (
                name.clone(),
                acp_agent_registry::AgentCommandSpec {
                    display_name: name.trim().to_string(),
                    command: spec.command.clone(),
                    args: spec.args.clone(),
                    env: spec.env.clone(),
                },
            )
        })
        .collect()
}

fn to_schema_acp_config(spec: acp_agent_registry::AgentCommandSpec) -> config::schema::AcpAgentConfig {
    config::schema::AcpAgentConfig { command: spec.command, args: spec.args, env: spec.env }
}

pub fn lookup_acp_command(
    cfg: &config::schema::Config,
    model: &provider::Model,
    merged_options: &Value,
) -> Option<(String, config::schema::AcpAgentConfig)> {
    let overrides = acp_override_specs(cfg);
    let explicit_preferred = merged_options
        .get("acp_agent")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(preferred) = explicit_preferred {
        return resolve_agent_spec_with_overrides(preferred, Some(&overrides))
            .map(|spec| (preferred.to_string(), to_schema_acp_config(spec)));
    }

    let model_preferred = model.api.id.trim();
    if !model_preferred.is_empty()
        && let Some(spec) = resolve_agent_spec_with_overrides(model_preferred, Some(&overrides)) {
            return Some((model_preferred.to_string(), to_schema_acp_config(spec)));
        }

    resolve_agent_spec_with_overrides(DEFAULT_AGENT_NAME, Some(&overrides))
        .map(|spec| (DEFAULT_AGENT_NAME.to_string(), to_schema_acp_config(spec)))
}

fn parse_enum_option<T>(merged_options: &Value, key: &str) -> Result<Option<T>, Error>
where
    T: serde::de::DeserializeOwned,
{
    let Some(value) = merged_options.get(key) else {
        return Ok(None);
    };
    let Some(value) = value.as_str() else {
        return Err(acp_option_error(format!("{key} must be a string")));
    };
    serde_json::from_value::<T>(Value::String(value.to_string()))
        .map(Some)
        .map_err(|_| acp_option_error(format!("invalid {key}: {value}")))
}

fn parse_string_option(merged_options: &Value, key: &str) -> Result<Option<String>, Error> {
    let Some(value) = merged_options.get(key) else {
        return Ok(None);
    };
    let Some(value) = value.as_str() else {
        return Err(acp_option_error(format!("{key} must be a string")));
    };
    let trimmed = value.trim();
    Ok((!trimmed.is_empty()).then(|| trimmed.to_string()))
}

fn parse_bool_option(merged_options: &Value, key: &str) -> Result<bool, Error> {
    let Some(value) = merged_options.get(key) else {
        return Ok(false);
    };
    value.as_bool().ok_or_else(|| acp_option_error(format!("{key} must be a boolean")))
}

fn parse_string_array_option(
    merged_options: &Value,
    key: &str,
) -> Result<Option<Vec<String>>, Error> {
    let Some(value) = merged_options.get(key) else {
        return Ok(None);
    };
    let Some(items) = value.as_array() else {
        return Err(acp_option_error(format!("{key} must be an array of strings")));
    };

    let mut parsed = Vec::new();
    for item in items {
        let Some(item) = item.as_str() else {
            return Err(acp_option_error(format!("{key} must be an array of strings")));
        };
        let trimmed = item.trim();
        if !trimmed.is_empty() {
            parsed.push(trimmed.to_string());
        }
    }

    Ok((!parsed.is_empty()).then_some(parsed))
}

fn parse_i64_option(merged_options: &Value, key: &str) -> Result<Option<i64>, Error> {
    let Some(value) = merged_options.get(key) else {
        return Ok(None);
    };
    if let Some(value) = value.as_i64() {
        return Ok(Some(value));
    }
    if let Some(value) = value.as_u64() {
        return i64::try_from(value)
            .map(Some)
            .map_err(|_| acp_option_error(format!("{key} is too large")));
    }
    Err(acp_option_error(format!("{key} must be an integer")))
}

fn config_option_value(value: &Value, key: &str) -> Result<Option<String>, Error> {
    if value.is_null() {
        return Ok(None);
    }
    if let Some(value) = value.as_str() {
        let trimmed = value.trim();
        return Ok((!trimmed.is_empty()).then(|| trimmed.to_string()));
    }
    if let Some(value) = value.as_bool() {
        return Ok(Some(value.to_string()));
    }
    if let Some(value) = value.as_i64() {
        return Ok(Some(value.to_string()));
    }
    if let Some(value) = value.as_u64() {
        return Ok(Some(value.to_string()));
    }
    if let Some(value) = value.as_f64() {
        return Ok(Some(value.to_string()));
    }
    Err(acp_option_error(format!("{key} must be a string, number, bool, or null")))
}

pub fn parse_acp_options<S>(
    merged_options: &Value,
    acp_agent_name: &str,
    acp_cfg: &config::schema::AcpAgentConfig,
) -> Result<ParsedAcpOptions<S>, Error> {
    let permission_mode =
        parse_enum_option::<PermissionMode>(merged_options, "acp_permission_mode")?;
    let full_access = parse_bool_option(merged_options, "full_access")?;
    let non_interactive_permissions = parse_enum_option::<NonInteractivePermissionPolicy>(
        merged_options,
        "acp_non_interactive_permissions",
    )?;
    let auth_policy = parse_enum_option::<AuthPolicy>(merged_options, "acp_auth_policy")?;
    let session_mode = parse_string_option(merged_options, "acp_session_mode")?;

    let model = parse_string_option(merged_options, "acp_session_model")?;
    let allowed_tools = parse_string_array_option(merged_options, "acp_allowed_tools")?;
    let max_turns = parse_i64_option(merged_options, "acp_max_turns")?;

    let session_options = (model.is_some() || allowed_tools.is_some() || max_turns.is_some())
        .then_some(AcpSessionOptions { model, allowed_tools, max_turns });

    let mut session_config_options = Vec::new();
    if let Some(config) = merged_options.get("acp_session_config") {
        let Some(config) = config.as_object() else {
            return Err(acp_option_error("acp_session_config must be an object"));
        };
        for (config_id, value) in config {
            if let Some(value) = config_option_value(value, config_id)? {
                session_config_options.push((
                    resolve_compatible_config_id(acp_agent_name, &acp_cfg.command, config_id),
                    value,
                ));
            }
        }
    }

    if let Some(value) = merged_options.get("reasoning_effort") {
        let effort = serde_json::from_value::<vw_api_chat_identity::ReasoningEffortDto>(value.clone())
            .map_err(|_| acp_option_error("reasoning_effort must be a supported string"))?;
        let value = match effort {
            vw_api_chat_identity::ReasoningEffortDto::None => "none",
            vw_api_chat_identity::ReasoningEffortDto::Low => "low",
            vw_api_chat_identity::ReasoningEffortDto::Medium => "medium",
            vw_api_chat_identity::ReasoningEffortDto::High => "high",
            vw_api_chat_identity::ReasoningEffortDto::Xhigh => "xhigh",
            vw_api_chat_identity::ReasoningEffortDto::Max => "max",
            vw_api_chat_identity::ReasoningEffortDto::Minimal => "minimal",
        };
        let config_id =
            resolve_compatible_config_id(acp_agent_name, &acp_cfg.command, "reasoning_effort");
        if !session_config_options.iter().any(|(id, _)| is_reasoning_config_id(id)) {
            session_config_options.push((config_id, value.to_string()));
        }
    }

    for implicit_key in ["thought_level"] {
        let Some(value) = merged_options.get(implicit_key) else {
            continue;
        };
        let config_id =
            resolve_compatible_config_id(acp_agent_name, &acp_cfg.command, implicit_key);
        if session_config_options.iter().any(|(id, _)| is_reasoning_config_id(id)) {
            continue;
        }
        if let Some(value) = config_option_value(value, implicit_key)? {
            session_config_options.push((config_id, value));
        }
    }

    Ok(ParsedAcpOptions {
        runtime_identity: None,
        desktop_workspace: None,
        skill_mounts: Vec::new(),
        skill_view: None,
        mcp_servers: Vec::new(),
        workflow_mcp: None,
        permission_mode,
        full_access,
        non_interactive_permissions,
        auth_policy,
        session_mode,
        claude_settings: Default::default(),
        session_options,
        session_config_options,
    })
}


pub(super) fn native_patch(
    options: &Value, backend: &str, local: bool,
) -> Result<Option<Option<vw_api_acp_model::native_options::AcpNativeSelection>>, Error> {
    use vw_api_acp_model::native_options::{ACP_NATIVE_SELECTION, AcpNativeSelection};
    let Some(value) = options.get(ACP_NATIVE_SELECTION) else { return Ok(None) };
    let selection: Option<AcpNativeSelection> = serde_json::from_value(value.clone())
        .map_err(|_| acp_option_error("Invalid ACP native selection"))?;
    if !local || selection.as_ref().is_some_and(|s| s.backend != backend)
        || ["acp_session_model", "acp_session_config", "acp_session_mode"].iter()
            .any(|key| options.get(*key).is_some_and(|v| !v.is_null()))
    {
        return Err(acp_option_error("ACP native selection conflicts with the session binding or controls"));
    }
    Ok(Some(selection))
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod config_tests;

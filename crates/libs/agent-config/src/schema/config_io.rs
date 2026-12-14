use anyhow::{Context, Result, bail};
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use tokio::fs;
use config_aggregate::Config;

use super::CONFIG_AGENT_KEY;

pub fn normalize_top_level_table_aliases(raw_toml: &mut toml::Value) {
    let Some(root) = raw_toml.as_table_mut() else {
        return;
    };

    if root.contains_key("Gateway") {
        if root.contains_key("gateway") {
            let _ = root.remove("Gateway");
            tracing::warn!("Legacy table [Gateway] ignored because [gateway] is already present.");
        } else {
            let value = root.remove("Gateway").expect("Gateway exists after contains_key");
            root.insert("gateway".to_string(), value);
            tracing::warn!("Legacy table [Gateway] mapped to [gateway].");
        }
    }

    if root.contains_key("acp2") {
        if root.contains_key("acp") {
            let _ = root.remove("acp2");
            tracing::warn!("Legacy table [acp2] ignored because [acp] is already present.");
        } else {
            let value = root.remove("acp2").expect("acp2 exists after contains_key");
            root.insert("acp".to_string(), value);
            tracing::warn!("Legacy table [acp2] mapped to [acp].");
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn read_config_root_json(path: &Path) -> Result<serde_json::Value> {
    if !path.exists() {
        return Ok(serde_json::json!({}));
    }
    let contents = fs::read_to_string(path).await.context("Failed to read config file")?;
    if contents.trim().is_empty() {
        return Ok(serde_json::json!({}));
    }
    serde_json::from_str(&contents).context("Failed to parse config file")
}

pub fn merge_config_payload(target: &mut serde_json::Value, patch: serde_json::Value) {
    match (target, patch) {
        (serde_json::Value::Object(target_object), serde_json::Value::Object(patch_object)) => {
            for (key, patch_value) in patch_object {
                if patch_value.is_null() {
                    target_object.remove(&key);
                } else if let Some(current) = target_object.get_mut(&key) {
                    merge_config_payload(current, patch_value);
                } else {
                    target_object.insert(key, patch_value);
                }
            }
        }
        (target_value, patch_value) => *target_value = patch_value,
    }
}

#[cfg(target_arch = "wasm32")]
pub async fn read_config_root_json(_path: &Path) -> Result<serde_json::Value> {
    Ok(serde_json::json!({}))
}

pub fn extract_config_payload(root: &serde_json::Value) -> Option<serde_json::Value> {
    let obj = root.as_object()?;
    if obj.is_empty() { None } else { Some(root.clone()) }
}

pub fn upsert_config_payload(
    root: &mut serde_json::Value,
    config_payload: serde_json::Value,
) {
    if !root.is_object() {
        *root = serde_json::json!({});
    }
    let root_obj = root.as_object_mut().expect("root initialized as JSON object");

    root_obj.remove(CONFIG_AGENT_KEY);
    root_obj.remove("model");
    root_obj.remove("model_provider");

    if let Some(config_obj) = config_payload.as_object() {
        for (key, value) in config_obj {
            if key == CONFIG_AGENT_KEY {
                continue;
            }
            root_obj.insert(key.clone(), value.clone());
        }
    }
}

pub fn normalize_legacy_alias_conflicts(config_payload: &mut serde_json::Value) {
    let Some(obj) = config_payload.as_object_mut() else {
        return;
    };

    if obj.contains_key("default_model") && obj.contains_key("model") {
        obj.remove("model");
    }

    if obj.contains_key("default_provider") && obj.contains_key("model_provider") {
        obj.remove("model_provider");
    }

    if obj.contains_key("acp") && obj.contains_key("acp2") {
        obj.remove("acp2");
    } else if !obj.contains_key("acp")
        && let Some(value) = obj.remove("acp2")
    {
        obj.insert("acp".to_string(), value);
    }
}

pub fn parse_config_contents(contents: &str) -> Result<Config> {
    if contents.trim().is_empty() {
        bail!("config source is empty");
    }

    match serde_json::from_str::<serde_json::Value>(contents) {
        Ok(mut payload) => {
            if !payload.is_object() {
                bail!("config JSON root must be an object");
            }
            normalize_legacy_alias_conflicts(&mut payload);
            let normalized =
                serde_json::to_string(&payload).context("Failed to normalize JSON config")?;
            let mut deserializer = serde_json::Deserializer::from_str(&normalized);
            deserialize_config(&mut deserializer, "JSON")
        }
        Err(json_error) => {
            let mut raw_toml: toml::Value = toml::from_str(contents).with_context(|| {
                format!("Failed to parse config as JSON or TOML; JSON error: {json_error}")
            })?;
            normalize_top_level_table_aliases(&mut raw_toml);
            let normalized =
                toml::to_string(&raw_toml).context("Failed to normalize TOML config")?;
            let deserializer = toml::Deserializer::parse(&normalized)
                .context("Failed to prepare normalized TOML config")?;
            deserialize_config(deserializer, "TOML")
        }
    }
}

pub(super) fn remove_retired_acp_bindings(config: &mut Config) {
    const BACKEND: &str = "devin";
    config.agents.retain(|_, agent| {
        !matches!(
            &agent.runtime,
            config_agent_profile::AgentRuntime::Acp { backend } if backend == BACKEND
        )
    });
    config.acp.remove(BACKEND);
}

fn deserialize_config<'de, D>(deserializer: D, format: &str) -> Result<Config>
where
    D: serde::Deserializer<'de>,
{
    let mut ignored_paths = Vec::new();
    let mut config = serde_ignored::deserialize(deserializer, |path| {
        ignored_paths.push(path.to_string());
    })
    .map_err(|error| anyhow::anyhow!("Failed to deserialize {format} config: {error}"))?;

    for path in ignored_paths {
        tracing::warn!(key = %path, format, "Unknown config key ignored during migration");
    }
    remove_retired_acp_bindings(&mut config);
    Ok(config)
}

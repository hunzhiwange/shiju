use super::config_io::{
    extract_config_payload, merge_config_payload, normalize_legacy_alias_conflicts,
    normalize_top_level_table_aliases, read_config_root_json, remove_retired_acp_bindings,
};
use super::config_secrets::{decrypt_config_secrets, encrypt_config_secrets};
use super::config_validate::validate_config;
use anyhow::{Context, Result, bail};
use config_aggregate::Config;
use serde_json::Value;
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use tokio::fs;
use vw_api_transport::id::TenantScope;

#[cfg(not(target_arch = "wasm32"))]
pub trait ConfigLoadStore: Clone + Send + 'static {
    fn get(&self, tenant: &TenantScope) -> Result<Option<String>>;
    fn get_project(&self, tenant: &TenantScope, project: &str) -> Result<Option<String>>;
    fn initialize_if_absent(&self, tenant: &TenantScope, payload: &str) -> Result<bool>;
}
pub fn is_retired_agent_tool_policy(path: &str) -> bool {
    let mut segments = path.split('.');
    matches!(segments.next(), Some("agents"))
        && segments.next().is_some()
        && matches!(segments.next(), Some("tool_policy"))
        && segments.next().is_none()
}

fn log_ignored_config_key(path: &str) {
    if is_retired_agent_tool_policy(path) {
        tracing::debug!(key = %path, "Retired config key ignored");
    } else {
        tracing::warn!(key = %path, "Unknown config key ignored");
    }
}

pub fn config_json_path(vibewindow_dir: &Path) -> PathBuf {
    vibewindow_dir.join(config_runtime_paths::CONFIG_JSON_FILENAME)
}

pub async fn load_config_from_toml_path(
    config_path: &Path,
    workspace_dir: PathBuf,
    vibewindow_dir: &Path,
    resolution_source: &str,
    apply_env_overrides: fn(&mut Config),
) -> Result<Config> {
    #[cfg(target_arch = "wasm32")]
    anyhow::bail!("Not supported in WASM");

    #[cfg(not(target_arch = "wasm32"))]
    {
        let contents =
            fs::read_to_string(config_path).await.context("Failed to read config file")?;
        let mut raw_toml: toml::Value =
            toml::from_str(&contents).context("Failed to parse config file")?;
        normalize_top_level_table_aliases(&mut raw_toml);
        let normalized_contents =
            toml::to_string(&raw_toml).context("Failed to normalize config file")?;

        let mut ignored_paths: Vec<String> = Vec::new();
        let deserializer = toml::Deserializer::parse(&normalized_contents)
            .context("Failed to prepare normalized config")?;
        let mut config: Config = serde_ignored::deserialize(deserializer, |path| {
            ignored_paths.push(path.to_string());
        })
        .context("Failed to deserialize config file")?;

        for path in ignored_paths {
            log_ignored_config_key(&path);
        }
        config.config_path = config_path.to_path_buf();
        config.workspace_dir = workspace_dir;
        remove_retired_acp_bindings(&mut config);
        decrypt_config_secrets(&mut config, vibewindow_dir)?;
        apply_env_overrides(&mut config);
        validate_config(&config)?;
        tracing::debug!(
            path = %config.config_path.display(),
            workspace = %config.workspace_dir.display(),
            source = resolution_source,
            initialized = false,
            "Config loaded"
        );
        Ok(config)
    }
}

pub(crate) fn deserialize_config_value(mut config_payload: Value) -> Result<(Config, Vec<String>)> {
    if !config_payload.is_object() {
        bail!("config payload root must be an object");
    }

    normalize_legacy_alias_conflicts(&mut config_payload);
    let mut ignored_paths = Vec::new();
    let config: Config = serde_ignored::deserialize(config_payload, |path| {
        ignored_paths.push(path.to_string());
    })
    .context("Failed to deserialize config payload")?;
    Ok((config, ignored_paths))
}

pub fn decode_json_config_with_environment(
    config_payload: Value,
    config_path: &Path,
    workspace_dir: PathBuf,
    vibewindow_dir: &Path,
    apply_environment: impl FnOnce(&mut Config),
) -> Result<Config> {
    let (mut config, ignored_paths) = deserialize_config_value(config_payload)?;

    for path in ignored_paths {
        log_ignored_config_key(&path);
    }
    config.config_path = config_path.to_path_buf();
    config.workspace_dir = workspace_dir;
    remove_retired_acp_bindings(&mut config);
    decrypt_config_secrets(&mut config, vibewindow_dir)?;
    apply_environment(&mut config);
    validate_config(&config)?;
    Ok(config)
}

fn log_loaded_config(config: &Config, resolution_source: &str, initialized: bool) {
    tracing::debug!(
        path = %config.config_path.display(),
        workspace = %config.workspace_dir.display(),
        source = resolution_source,
        initialized,
        "Config loaded"
    );
}

pub async fn load_config_from_json_root(
    config_path: &Path,
    workspace_dir: PathBuf,
    vibewindow_dir: &Path,
    resolution_source: &str,
    apply_env_overrides: fn(&mut Config),
) -> Result<Option<Config>> {
    #[cfg(target_arch = "wasm32")]
    return Ok(None);

    #[cfg(not(target_arch = "wasm32"))]
    {
        let root = read_config_root_json(config_path).await?;
        let Some(config_payload) = extract_config_payload(&root) else {
            return Ok(None);
        };
        let config = decode_json_config_with_environment(
            config_payload,
            config_path,
            workspace_dir,
            vibewindow_dir,
            apply_env_overrides,
        )?;
        log_loaded_config(&config, resolution_source, false);
        Ok(Some(config))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn default_tenant_payload(config_path: &Path, workspace_dir: &Path) -> Result<String> {
    let mut config = Config {
        config_path: config_path.to_path_buf(),
        workspace_dir: workspace_dir.to_path_buf(),
        ..Config::default()
    };
    validate_config(&config)?;
    encrypt_config_secrets(&mut config)?;
    serde_json::to_string(&config).context("serialize default tenant system config")
}

#[cfg(not(target_arch = "wasm32"))]
pub fn decode_tenant_config(
    base_payload: &str,
    project_payload: Option<&str>,
    config_path: &Path,
    workspace_dir: PathBuf,
    vibewindow_dir: &Path,
    apply_environment: impl FnOnce(&mut Config),
) -> Result<Config> {
    let mut merged_payload: Value = serde_json::from_str(base_payload)
        .context("Failed to parse tenant system config payload")?;
    if !merged_payload.is_object() {
        bail!("tenant system config payload root must be an object");
    }

    if let Some(project_payload) = project_payload {
        let mut project_override: Value = serde_json::from_str(project_payload)
            .context("Failed to parse tenant project config payload")?;
        let Some(override_object) = project_override.as_object_mut() else {
            bail!("tenant project config payload root must be an object");
        };
        override_object.remove("agents");
        override_object.remove("worktree_settings");
        merge_config_payload(&mut merged_payload, project_override);
    }

    decode_json_config_with_environment(
        merged_payload,
        config_path,
        workspace_dir,
        vibewindow_dir,
        apply_environment,
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_config_for_tenant_from_store_sync<S: ConfigLoadStore>(
    store: &S,
    tenant: &TenantScope,
    project_root: Option<&Path>,
    vibewindow_dir: &Path,
    workspace_dir: PathBuf,
    resolution_source: &str,
    apply_environment: impl Fn(&mut Config),
) -> Result<(Config, bool)> {
    let project_key = project_root
        .map(|root| root.to_str().map(str::to_owned).context("Project root must be valid UTF-8"))
        .transpose()?;
    let config_path = config_json_path(vibewindow_dir);
    let stored_payload = store.get(tenant)?;
    let project_payload =
        project_key.as_deref().map(|key| store.get_project(tenant, key)).transpose()?.flatten();
    let decode = |payload: &str| {
        decode_tenant_config(
            payload,
            project_payload.as_deref(),
            &config_path,
            workspace_dir.clone(),
            vibewindow_dir,
            &apply_environment,
        )
    };
    let (config, initialized) = if let Some(payload) = stored_payload {
        (decode(&payload)?, false)
    } else {
        let payload = default_tenant_payload(&config_path, &workspace_dir)?;
        let config = decode(&payload)?;
        if store.initialize_if_absent(tenant, &payload)? {
            (config, true)
        } else {
            let winner = store.get(tenant)?.context("tenant system config disappeared")?;
            (decode(&winner)?, false)
        }
    };
    log_loaded_config(&config, resolution_source, initialized);
    Ok((config, initialized))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn load_config_for_tenant_from_store<S: ConfigLoadStore>(
    store: &S,
    tenant: &TenantScope,
    project_root: Option<&Path>,
    vibewindow_dir: &Path,
    workspace_dir: PathBuf,
    resolution_source: &str,
    apply_environment: impl Fn(&mut Config) + Send + 'static,
) -> Result<Config> {
    let vibewindow_dir = vibewindow_dir.to_path_buf();
    let project_root = project_root.map(Path::to_path_buf);
    let resolution_source = resolution_source.to_string();
    let store = store.clone();
    let tenant = tenant.clone();
    let (config, _) = tokio::task::spawn_blocking(move || {
        load_config_for_tenant_from_store_sync(
            &store,
            &tenant,
            project_root.as_deref(),
            &vibewindow_dir,
            workspace_dir,
            &resolution_source,
            apply_environment,
        )
        .map(|(config, initialized)| (Box::new(config), initialized))
    })
    .await
    .context("join system config load task")??;
    Ok(*config)
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn read_for_patch<S: ConfigLoadStore>(
    store: &S,
    tenant: &TenantScope,
    config_dir: &Path,
    workspace_dir: &Path,
    apply_env_overrides: fn(&mut Config),
) -> Result<(Config, Option<String>)> {
    let store = store.clone();
    let tenant = tenant.clone();
    let snapshot = tokio::task::spawn_blocking(move || store.get(&tenant))
        .await
        .context("join system config load task")??;
    let config_path = config_json_path(config_dir);
    let default;
    let payload = match snapshot.as_deref() {
        Some(payload) => payload,
        None => {
            default = default_tenant_payload(&config_path, workspace_dir)?;
            &default
        }
    };
    let config = decode_tenant_config(
        payload,
        None,
        &config_path,
        workspace_dir.to_path_buf(),
        config_dir,
        apply_env_overrides,
    )?;
    Ok((config, snapshot))
}

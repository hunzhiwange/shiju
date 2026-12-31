#[cfg(test)]
use anyhow::Context;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use tokio::fs;

const ACTIVE_WORKSPACE_STATE_FILE: &str = "active_workspace.toml";

#[derive(Debug, Serialize, Deserialize)]
struct ActiveWorkspaceState {
    config_dir: String,
}

pub fn default_config_and_workspace_dirs() -> Result<(PathBuf, PathBuf)> {
    let config_dir = default_config_dir()?;
    Ok((config_dir.clone(), config_dir.join("workspace")))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn default_config_dir() -> Result<PathBuf> {
    let home = crate::runtime_home::config_home()?;
    Ok(config_runtime_paths::home_config_dir(home))
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn default_config_dir() -> Result<PathBuf> {
    Ok(config_runtime_paths::root_config_dir())
}

fn active_workspace_state_path(marker_root: &Path) -> PathBuf {
    marker_root.join(ACTIVE_WORKSPACE_STATE_FILE)
}

#[cfg(test)]
pub(super) fn is_temp_directory(path: &Path) -> bool {
    let temp = std::env::temp_dir();
    let canon_temp = temp.canonicalize().unwrap_or_else(|_| temp.clone());
    let canon_path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    canon_path.starts_with(&canon_temp)
}

#[cfg(not(target_arch = "wasm32"))]
fn load_persisted_workspace_dirs_sync(
    default_config_dir: &Path,
) -> Result<Option<(PathBuf, PathBuf)>> {
    let state_path = active_workspace_state_path(default_config_dir);

    if !state_path.exists() {
        return Ok(None);
    }

    let contents = match std::fs::read_to_string(&state_path) {
        Ok(contents) => contents,
        Err(error) => {
            tracing::warn!(
                "Failed to read active workspace marker {}: {error}",
                state_path.display()
            );
            return Ok(None);
        }
    };

    Ok(parse_persisted_workspace_dirs(&state_path, default_config_dir, &contents))
}

#[cfg(target_arch = "wasm32")]
fn load_persisted_workspace_dirs_sync(
    _default_config_dir: &Path,
) -> Result<Option<(PathBuf, PathBuf)>> {
    Ok(None)
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_persisted_workspace_dirs(
    state_path: &Path,
    default_config_dir: &Path,
    contents: &str,
) -> Option<(PathBuf, PathBuf)> {
    let state: ActiveWorkspaceState = match toml::from_str(contents) {
        Ok(state) => state,
        Err(error) => {
            tracing::warn!(
                "Failed to parse active workspace marker {}: {error}",
                state_path.display()
            );
            return None;
        }
    };

    let raw_config_dir = state.config_dir.trim();
    if raw_config_dir.is_empty() {
        tracing::warn!(
            "Ignoring active workspace marker {} because config_dir is empty",
            state_path.display()
        );
        return None;
    }

    let parsed_dir = PathBuf::from(raw_config_dir);
    let config_dir =
        if parsed_dir.is_absolute() { parsed_dir } else { default_config_dir.join(parsed_dir) };

    Some((config_dir.clone(), config_dir.join("workspace")))
}

#[cfg(not(target_arch = "wasm32"))]
async fn load_persisted_workspace_dirs(
    default_config_dir: &Path,
) -> Result<Option<(PathBuf, PathBuf)>> {
    let state_path = active_workspace_state_path(default_config_dir);

    if !state_path.exists() {
        return Ok(None);
    }

    let contents = match fs::read_to_string(&state_path).await {
        Ok(contents) => contents,
        Err(error) => {
            tracing::warn!(
                "Failed to read active workspace marker {}: {error}",
                state_path.display()
            );
            return Ok(None);
        }
    };

    Ok(parse_persisted_workspace_dirs(&state_path, default_config_dir, &contents))
}

#[cfg(target_arch = "wasm32")]
async fn load_persisted_workspace_dirs(
    _default_config_dir: &Path,
) -> Result<Option<(PathBuf, PathBuf)>> {
    Ok(None)
}

#[cfg(not(target_arch = "wasm32"))]
#[cfg(test)]
async fn remove_active_workspace_marker(marker_root: &Path) -> Result<()> {
    let state_path = active_workspace_state_path(marker_root);

    if !state_path.exists() {
        return Ok(());
    }

    fs::remove_file(&state_path).await.with_context(|| {
        format!("Failed to clear active workspace marker: {}", state_path.display())
    })?;

    if marker_root.exists() {
        sync_directory(marker_root).await?;
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
#[cfg(test)]
async fn remove_active_workspace_marker(_marker_root: &Path) -> Result<()> {
    Ok(())
}

#[cfg(target_arch = "wasm32")]
#[cfg(test)]
async fn write_active_workspace_marker(_marker_root: &Path, _config_dir: &Path) -> Result<()> {
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
#[cfg(test)]
async fn write_active_workspace_marker(marker_root: &Path, config_dir: &Path) -> Result<()> {
    fs::create_dir_all(marker_root).await.with_context(|| {
        format!("Failed to create active workspace marker root: {}", marker_root.display())
    })?;

    let state = ActiveWorkspaceState { config_dir: config_dir.to_string_lossy().into_owned() };
    let serialized =
        toml::to_string_pretty(&state).context("Failed to serialize active workspace marker")?;

    let temp_path =
        marker_root.join(format!(".{ACTIVE_WORKSPACE_STATE_FILE}.tmp-{}", uuid::Uuid::new_v4()));

    fs::write(&temp_path, serialized).await.with_context(|| {
        format!("Failed to write temporary active workspace marker: {}", temp_path.display())
    })?;

    let state_path = active_workspace_state_path(marker_root);
    if let Err(error) = fs::rename(&temp_path, &state_path).await {
        let _ = fs::remove_file(&temp_path).await;
        anyhow::bail!(
            "Failed to atomically persist active workspace marker {}: {error}",
            state_path.display()
        );
    }

    sync_directory(marker_root).await?;
    Ok(())
}

#[cfg(test)]
pub(super) async fn persist_active_workspace_config_dir_with_default(
    config_dir: &Path,
    default_config_dir: &Path,
) -> Result<()> {
    #[cfg(not(test))]
    if is_temp_directory(config_dir) {
        tracing::warn!(
            path = %config_dir.display(),
            "Refusing to persist temp directory as active workspace marker"
        );
        return Ok(());
    }

    if config_dir == default_config_dir {
        remove_active_workspace_marker(default_config_dir).await?;
        return Ok(());
    }

    write_active_workspace_marker(config_dir, config_dir).await?;

    if let Err(error) = write_active_workspace_marker(default_config_dir, config_dir).await {
        tracing::warn!(
            selected_config_dir = %config_dir.display(),
            default_config_dir = %default_config_dir.display(),
            "Failed to mirror active workspace marker to default HOME config root; continuing with selected-root marker only: {error}"
        );
    }

    Ok(())
}

pub fn resolve_config_dir_for_workspace(workspace_dir: &Path) -> (PathBuf, PathBuf) {
    let workspace_config_dir = workspace_dir.to_path_buf();

    if workspace_config_dir.join("config.json").exists() {
        return (workspace_config_dir.clone(), workspace_config_dir.join("workspace"));
    }
    let legacy_config_dir = workspace_dir.parent().map(|parent| parent.join(".vibewindow"));
    if let Some(legacy_dir) = legacy_config_dir {
        if legacy_dir.join("config.json").exists() {
            return (legacy_dir, workspace_config_dir);
        }
        if workspace_dir.file_name().is_some_and(|name| name == std::ffi::OsStr::new("workspace")) {
            return (legacy_dir, workspace_config_dir);
        }
    }

    (workspace_config_dir.clone(), workspace_config_dir.join("workspace"))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigResolutionSource {
    EnvConfigDir,
    EnvWorkspace,
    ActiveWorkspaceMarker,
    DefaultConfigDir,
}

impl ConfigResolutionSource {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EnvConfigDir => "VIBEWINDOW_CONFIG_DIR",
            Self::EnvWorkspace => "VIBEWINDOW_WORKSPACE",
            Self::ActiveWorkspaceMarker => "active_workspace.toml",
            Self::DefaultConfigDir => "default",
        }
    }
}

pub fn resolve_runtime_config_dirs_sync(
    default_vibewindow_dir: &Path,
    default_workspace_dir: &Path,
) -> Result<(PathBuf, PathBuf, ConfigResolutionSource)> {
    let env_config_dir = std::env::var("VIBEWINDOW_CONFIG_DIR").ok();
    let env_workspace = std::env::var("VIBEWINDOW_WORKSPACE").ok();
    resolve_runtime_config_dirs_from_env_sync(
        default_vibewindow_dir,
        default_workspace_dir,
        env_config_dir.as_deref(),
        env_workspace.as_deref(),
    )
}

fn resolve_runtime_config_dirs_from_env_sync(
    default_vibewindow_dir: &Path,
    default_workspace_dir: &Path,
    env_config_dir: Option<&str>,
    env_workspace: Option<&str>,
) -> Result<(PathBuf, PathBuf, ConfigResolutionSource)> {
    if let Some(custom_config_dir) = env_config_dir {
        let custom_config_dir = custom_config_dir.trim();
        if !custom_config_dir.is_empty() {
            let vibewindow_dir = PathBuf::from(custom_config_dir);
            return Ok((
                vibewindow_dir.clone(),
                vibewindow_dir.join("workspace"),
                ConfigResolutionSource::EnvConfigDir,
            ));
        }
    }

    if let Some(custom_workspace) = env_workspace
        && !custom_workspace.is_empty()
    {
        let (vibewindow_dir, workspace_dir) =
            resolve_config_dir_for_workspace(&PathBuf::from(custom_workspace));
        return Ok((vibewindow_dir, workspace_dir, ConfigResolutionSource::EnvWorkspace));
    }

    if let Some((vibewindow_dir, workspace_dir)) =
        load_persisted_workspace_dirs_sync(default_vibewindow_dir)?
    {
        return Ok((vibewindow_dir, workspace_dir, ConfigResolutionSource::ActiveWorkspaceMarker));
    }

    Ok((
        default_vibewindow_dir.to_path_buf(),
        default_workspace_dir.to_path_buf(),
        ConfigResolutionSource::DefaultConfigDir,
    ))
}

pub async fn resolve_runtime_config_dirs(
    default_vibewindow_dir: &Path,
    default_workspace_dir: &Path,
) -> Result<(PathBuf, PathBuf, ConfigResolutionSource)> {
    let env_config_dir = std::env::var("VIBEWINDOW_CONFIG_DIR").ok();
    let env_workspace = std::env::var("VIBEWINDOW_WORKSPACE").ok();
    resolve_runtime_config_dirs_from_env(
        default_vibewindow_dir,
        default_workspace_dir,
        env_config_dir.as_deref(),
        env_workspace.as_deref(),
    )
    .await
}

pub(super) async fn resolve_runtime_config_dirs_from_env(
    default_vibewindow_dir: &Path,
    default_workspace_dir: &Path,
    env_config_dir: Option<&str>,
    env_workspace: Option<&str>,
) -> Result<(PathBuf, PathBuf, ConfigResolutionSource)> {
    if let Some(custom_config_dir) = env_config_dir {
        let custom_config_dir = custom_config_dir.trim();
        if !custom_config_dir.is_empty() {
            let vibewindow_dir = PathBuf::from(custom_config_dir);
            return Ok((
                vibewindow_dir.clone(),
                vibewindow_dir.join("workspace"),
                ConfigResolutionSource::EnvConfigDir,
            ));
        }
    }

    if let Some(custom_workspace) = env_workspace
        && !custom_workspace.is_empty()
    {
        let (vibewindow_dir, workspace_dir) =
            resolve_config_dir_for_workspace(&PathBuf::from(custom_workspace));
        return Ok((vibewindow_dir, workspace_dir, ConfigResolutionSource::EnvWorkspace));
    }

    if let Some((vibewindow_dir, workspace_dir)) =
        load_persisted_workspace_dirs(default_vibewindow_dir).await?
    {
        return Ok((vibewindow_dir, workspace_dir, ConfigResolutionSource::ActiveWorkspaceMarker));
    }

    Ok((
        default_vibewindow_dir.to_path_buf(),
        default_workspace_dir.to_path_buf(),
        ConfigResolutionSource::DefaultConfigDir,
    ))
}

#[cfg(test)]
pub(crate) async fn persist_active_workspace_marker(
    default_config_dir: &Path,
    config_dir: &Path,
) -> Result<()> {
    write_active_workspace_marker(default_config_dir, config_dir).await
}

#[cfg(test)]
pub(crate) async fn clear_active_workspace_marker(default_config_dir: &Path) -> Result<()> {
    remove_active_workspace_marker(default_config_dir).await
}

#[cfg(unix)]
#[cfg(test)]
pub(crate) async fn sync_directory(path: &Path) -> Result<()> {
    let file = tokio::fs::File::open(path).await?;
    file.sync_all().await?;
    Ok(())
}

#[cfg(not(unix))]
#[cfg(test)]
pub(crate) async fn sync_directory(_path: &Path) -> Result<()> {
    Ok(())
}

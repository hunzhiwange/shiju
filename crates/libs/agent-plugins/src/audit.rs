use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Component, Path, PathBuf};

use plugin_types::path_audit::validate_component_path;
use plugin_types::PluginPath;

pub fn canonical_plugin_root(plugin_root: &Path) -> Result<PathBuf> {
    let metadata = fs::symlink_metadata(plugin_root).with_context(|| {
        format!("failed to read plugin root metadata: {}", plugin_root.display())
    })?;
    if metadata.file_type().is_symlink() {
        bail!("Plugin root must not be a symlink: {}", plugin_root.display());
    }
    if !metadata.is_dir() {
        bail!("Plugin root must be a directory: {}", plugin_root.display());
    }

    plugin_root
        .canonicalize()
        .with_context(|| format!("failed to canonicalize plugin root: {}", plugin_root.display()))
}

pub fn plugin_manifest_path(canonical_root: &Path) -> Result<PathBuf> {
    for directory in [".vibewindow-plugin", ".shiju-plugin", ".codex-plugin", ".claude-plugin", ".cursor-plugin"] {
        let relative = Path::new(directory).join("plugin.json");
        ensure_no_symlink_components(canonical_root, &relative, "plugin.json")?;
        let path = canonical_root.join(&relative);
        match fs::symlink_metadata(&path) {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(error).with_context(|| {
                    format!("failed to inspect plugin manifest: {}", path.display())
                });
            }
        }
        let canonical_path = path.canonicalize().with_context(|| {
            format!("failed to canonicalize plugin manifest: {}", path.display())
        })?;
        if !canonical_path.starts_with(canonical_root) {
            bail!("Plugin manifest path escapes plugin root: {}", path.display());
        }
        if !canonical_path.is_file() {
            bail!("Plugin manifest must be a file: {}", path.display());
        }
        return Ok(canonical_path);
    }
    bail!("plugin manifest not found under {}: plugin.json", canonical_root.display())
}

pub fn resolve_component_path(
    canonical_root: &Path,
    field: &str,
    raw: &str,
) -> Result<PluginPath> {
    validate_component_path(field, raw)?;

    let relative = Path::new(raw);
    if relative.is_absolute() {
        bail!("Plugin manifest field {field} path must be relative to plugin root: {raw}");
    }

    ensure_no_symlink_components(canonical_root, relative, field)?;

    let path = canonical_root.join(relative);
    let canonical_path = path
        .canonicalize()
        .with_context(|| format!("Plugin manifest field {field} path does not exist: {raw}"))?;
    if !canonical_path.starts_with(canonical_root) {
        bail!("Plugin manifest field {field} path escapes plugin root: {raw}");
    }

    Ok(PluginPath { raw: raw.to_string(), canonical_path })
}

fn ensure_no_symlink_components(canonical_root: &Path, relative: &Path, field: &str) -> Result<()> {
    let mut current = canonical_root.to_path_buf();

    for component in relative.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                bail!(
                    "Plugin manifest field {field} path escapes plugin root or contains a parent component: {}",
                    relative.display()
                );
            }
            Component::Normal(part) => {
                current.push(part);
                match fs::symlink_metadata(&current) {
                    Ok(metadata) if metadata.file_type().is_symlink() => {
                        bail!(
                            "Plugin manifest field {field} path includes symlink: {}",
                            current.display()
                        );
                    }
                    Ok(_) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => {
                        return Err(error).with_context(|| {
                            format!(
                                "failed to inspect plugin manifest field {field} path: {}",
                                current.display()
                            )
                        });
                    }
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                bail!(
                    "Plugin manifest field {field} path must be relative: {}",
                    relative.display()
                );
            }
        }
    }

    Ok(())
}

#[cfg(test)]
#[path = "audit_tests.rs"]
mod audit_tests;

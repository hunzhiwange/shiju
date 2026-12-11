//! Built-in packages embedded in the gateway distributed on each desktop platform.

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
use anyhow::{Context, Result, bail, ensure};
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
use std::{fs, path::Path};

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
use crate::install::{ensure_install_root, ensure_installed_plugin_dir};
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
use crate::{PluginIdentity, load_plugin_manifest, transaction_install};

const COMPUTER_CONTROL_ID: &str = "shiju-computer-control";
const DEMO_ID: &str = "vibewindow-demo-plugin";

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
macro_rules! package_files {
    ($directory:literal, $($file:literal),+ $(,)?) => {
        &[$(($file, include_bytes!(concat!("../../../../plugins/", $directory, "/", $file)))),+]
    };
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
const PACKAGES: &[(&str, &[(&str, &[u8])])] = &[
    (
        COMPUTER_CONTROL_ID,
        package_files!(
            "shiju-computer-control",
            ".codex-plugin/plugin.json",
            "README.md",
            "skills/computer-control/SKILL.md",
        ),
    ),
    (
        DEMO_ID,
        package_files!(
            "shiju-demo-plugin",
            ".vibewindow-plugin/plugin.json",
            ".mcp.json",
            "README.md",
            "assets/icon.svg",
            "assets/logo.svg",
            "assets/screenshot.svg",
            "hooks/hooks.json",
            "scripts/demo_hook.py",
            "scripts/demo_mcp_server.py",
            "skills/demo-plugin-guide/SKILL.md",
        ),
    ),
];

/// Match the stable local ID so the same name from a marketplace stays independent.
pub fn is_builtin_plugin(id: &str) -> bool {
    matches!(id, COMPUTER_CONTROL_ID | DEMO_ID)
}

/// Native computer control requires the macOS execution service.
pub fn is_plugin_supported_on_platform(identity: &crate::PluginIdentity) -> bool {
    cfg!(target_os = "macos")
        || identity.name() != COMPUTER_CONTROL_ID
        || identity.marketplace_name().is_some()
}

/// Install missing built-in packages using the same audited transaction as local plugins.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
pub fn seed_bundled_plugins(plugins_dir: &Path) -> Result<()> {
    ensure_install_root(plugins_dir)?;
    let mut failures = Vec::new();
    for (name, files) in PACKAGES {
        if let Err(error) = seed_plugin(files, plugins_dir, name) {
            failures.push(format!("{name}: {error:#}"));
        }
    }
    if !failures.is_empty() {
        bail!("failed to seed bundled plugins: {}", failures.join(" | "));
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn seed_plugin(files: &[(&str, &[u8])], plugins_dir: &Path, name: &str) -> Result<()> {
    let destination = plugins_dir.join(name);
    if destination.try_exists()? {
        return ensure_installed_plugin_dir(&destination, name);
    }

    let staging = tempfile::Builder::new().prefix(".shiju-builtin-").tempdir_in(plugins_dir)?;
    let source = staging.path().join(name);
    for (relative, contents) in files {
        let path = source.join(relative);
        fs::create_dir_all(path.parent().context("missing bundled file directory")?)?;
        if cfg!(windows) && name == DEMO_ID && matches!(*relative, ".mcp.json" | "hooks/hooks.json")
        {
            // Standard Python 3 installations expose python.exe on Windows.
            fs::write(path, windows_demo_config(relative, contents)?)?;
        } else {
            fs::write(path, contents)?;
        }
    }

    let manifest = load_plugin_manifest(&source)?;
    ensure!(manifest.name == name, "unexpected bundled plugin name: {}", manifest.name);
    if let Err(error) = transaction_install::install_package_with_source(
        &manifest,
        PluginIdentity::local(name),
        plugins_dir,
        Some("builtin"),
    ) {
        // A concurrent launch or a manual installation may have published it first.
        ensure_installed_plugin_dir(&destination, name).map_err(|_| error)?;
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn windows_demo_config(relative: &str, contents: &[u8]) -> Result<Vec<u8>> {
    let mut document: serde_json::Value = serde_json::from_slice(contents)?;
    if relative == ".mcp.json" {
        let command = document
            .pointer_mut("/mcpServers/vibewindow-demo/command")
            .context("bundled Demo MCP command is missing")?;
        if command.as_str() == Some("python3") {
            *command = "python".into();
        }
    } else {
        let hooks = document["hooks"].as_array_mut().context("bundled Demo hooks are missing")?;
        for hook in hooks {
            if hook["command"].as_str() == Some("python3") {
                hook["command"] = "python".into();
            }
        }
    }
    Ok(serde_json::to_vec_pretty(&document)?)
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos", windows)))]
#[path = "bundled_tests.rs"]
mod tests;

//! 插件包管理的命令行处理入口。

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

use super::install::{
    install_plugin_from_source, remove_installed_plugin,
    set_plugin_enabled,
};
use super::{PluginCommands, PluginDiscoveryOptions, PluginManifest, discover_plugins};

/// 执行插件列表、审计、安装、启停和移除命令。
///
/// 各分支只输出完成后的结果；路径与清单错误原样向调用方传播。
pub fn handle_command(command: PluginCommands, config: &agent_config::runtime::Config, close_plugin: &dyn Fn(&Path), load_skills: &dyn Fn(&agent_config::runtime::Config) -> Vec<agent_skills::Skill>) -> Result<()> {
    let plugins_dir = install_dir_from_config(config);

    match command {
        PluginCommands::Marketplace { command } => {
            let config_dir = config.config_path.parent().context("missing config directory")?;
            match command {
                agent_cli_types::PluginMarketplaceCommands::Add { source } => {
                    let entry = super::add_plugin_marketplace(config_dir, Path::new(&source))?;
                    println!("Marketplace registered: {} at {}", entry.name, entry.root.display());
                }
                agent_cli_types::PluginMarketplaceCommands::List => {
                    for entry in super::list_plugin_marketplaces(config_dir)? {
                        println!("{} at {}", entry.name, entry.root.display());
                    }
                }
            }
            Ok(())
        }
        PluginCommands::Read { name } => {
            let config_dir = config.config_path.parent().context("missing config directory")?;
            let found = discover_plugins(&PluginDiscoveryOptions::new(
                &config.workspace_dir,
                config_dir,
                config.plugins.clone(),
            ))?
            .installed
            .into_iter()
            .find(|p| p.identity.as_key() == name);
            if let Some(plugin) = found {
                println!(
                    "{} {} ({})",
                    name,
                    plugin.manifest.version.as_deref().unwrap_or(""),
                    component_summary(&plugin.manifest)
                );
            } else {
                let entry = super::registered_plugin_entry(config_dir, &name)?;
                println!("{} (registered marketplace plugin)", entry.identity.as_key());
            }
            Ok(())
        }
        PluginCommands::Update { name, source } => {
            let preview = match source {
                Some(source) => super::prepare_plugin_upgrade(&source, &plugins_dir, &name)?,
                None => {
                    let entry = super::registered_plugin_entry(
                        config.config_path.parent().context("missing config directory")?,
                        &name,
                    )?;
                    super::prepare_plugin_marketplace_upgrade(&entry, &plugins_dir)?
                }
            };
            println!(
                "Updating {}: {} -> {}",
                name,
                preview.old_version.as_deref().unwrap_or(""),
                preview.new_version.as_deref().unwrap_or("")
            );
            super::upgrade::activate_plugin_upgrade(preview, close_plugin)?;
            println!("Plugin updated: {name}");
            Ok(())
        }
        PluginCommands::List => {
            let config_dir = config.config_path.parent().context("missing config directory")?;
            for registered in super::list_plugin_marketplaces(config_dir)? {
                for entry in
                    super::read_registered_marketplace(config_dir, &registered.name)?.plugins
                {
                    println!("Available: {}", entry.identity.as_key());
                }
            }
            list_plugins(config, &plugins_dir)
        }
        PluginCommands::Audit { source } => audit_plugin_source(&source, &plugins_dir),
        PluginCommands::Install { source } => {
            let result = if !Path::new(&source).exists()
                && super::PluginIdentity::parse_marketplace(&source).is_ok()
            {
                let entry = super::registered_plugin_entry(
                    config.config_path.parent().context("missing config directory")?,
                    &source,
                )?;
                super::install_plugin_marketplace_entry(&entry, &plugins_dir)?
            } else {
                install_plugin_from_source(&source, &plugins_dir)?
            };
            println!("{}", installation_message(&result, config, load_skills));
            Ok(())
        }
        PluginCommands::Enable { name } => {
            set_plugin_enabled(&plugins_dir, &name, true, close_plugin)?;
            println!("Plugin enabled: {name}");
            Ok(())
        }
        PluginCommands::Disable { name } => {
            set_plugin_enabled(&plugins_dir, &name, false, close_plugin)?;
            println!("Plugin disabled: {name}");
            Ok(())
        }
        PluginCommands::Remove { name } => {
            remove_installed_plugin(&plugins_dir, &name, close_plugin)?;
            println!("Plugin removed: {name}");
            Ok(())
        }
    }
}

pub fn installation_message(
    result: &super::PluginInstallResult,
    config: &agent_config::runtime::Config,
    load_skills: &dyn Fn(&agent_config::runtime::Config) -> Vec<agent_skills::Skill>,
) -> String {
    let mut message = format!(
        "Plugin installed: {} {} at {}",
        result.identity.as_key(),
        result.manifest.version.as_deref().unwrap_or(""),
        result.installed_dir.display()
    );
    match super::onboarding::entry(&result.manifest, &result.identity, &if result.manifest.onboarding_skill.is_some() { load_skills(config) } else { Vec::new() }) {
        Ok(Some(name)) => {
            message.push_str(&format!("\nOnboarding available on request: ${name}"));
        }
        Ok(None) => {}
        Err(error) => message.push_str(&format!("\nOnboarding unavailable: {error}")),
    }
    message
}

fn list_plugins(config: &agent_config::runtime::Config, plugins_dir: &Path) -> Result<()> {
    let config_dir = config
        .config_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| config.workspace_dir.clone());
    let options = PluginDiscoveryOptions::new(
        config.workspace_dir.clone(),
        config_dir,
        config.plugins.clone(),
    );
    let discovery = discover_plugins(&options)?;

    if discovery.installed.is_empty() {
        println!("No plugins installed.");
        return Ok(());
    }

    println!("Installed plugins ({}):", discovery.installed.len());
    for plugin in discovery.installed {
        let status = if plugin.disabled_marker.is_some() {
            "disabled"
        } else if !super::is_plugin_supported_on_platform(&plugin.identity) {
            "unsupported platform"
        } else {
            "enabled"
        };
        let components = component_summary(&plugin.manifest);
        let location = if plugin.source_dir == plugins_dir {
            "global"
        } else {
            plugin.source_dir.to_str().unwrap_or("custom")
        };
        println!(
            "  {} {} [{}] - {} ({})",
            plugin.identity.as_key(),
            plugin.manifest.version.as_deref().unwrap_or(""),
            status,
            components,
            location
        );
    }

    Ok(())
}

fn audit_plugin_source(source: &str, plugins_dir: &Path) -> Result<()> {
    let source = source.trim();
    if source.is_empty() {
        bail!("Plugin audit source cannot be empty");
    }

    let source_path = PathBuf::from(source);
    let target = if source_path.exists() { source_path } else { plugins_dir.join(source) };
    let manifest = super::load_plugin_manifest(&target)
        .with_context(|| format!("Plugin audit failed for {}", target.display()))?;
    println!(
        "Plugin audit passed: {} {} (components: {})",
        manifest.name,
        manifest.version.as_deref().unwrap_or(""),
        component_summary(&manifest)
    );

    Ok(())
}

fn component_summary(manifest: &PluginManifest) -> String {
    let mut components = Vec::new();
    if !manifest.skills.is_empty() {
        components.push("skills");
    }
    if manifest.mcp_servers.is_some() {
        components.push("mcp");
    }
    if !manifest.hooks.is_empty() {
        components.push("hooks");
    }
    if manifest.interface.is_some() {
        components.push("interface");
    }

    if components.is_empty() { "manifest".to_string() } else { components.join(",") }
}

pub fn install_dir_from_config(config: &agent_config::runtime::Config) -> PathBuf { config.config_path.parent().map(Path::to_path_buf).unwrap_or_else(|| config.workspace_dir.clone()).join("plugins") }

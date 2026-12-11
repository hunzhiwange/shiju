use super::seed_bundled_plugins;
use crate::install::{remove_installed_plugin, set_plugin_enabled};
use crate::{PluginDiscoveryOptions, discover_plugins};

#[test]
fn bundled_plugin_seeding_preserves_disable_and_rejects_uninstall() {
    let temp = tempfile::tempdir().unwrap();
    let name = "shiju-computer-control";
    let plugins = temp.path().join("plugins");
    seed_bundled_plugins(&plugins).unwrap();
    assert!(plugins.join(name).join(".codex-plugin/plugin.json").is_file());
    let options =
        PluginDiscoveryOptions::new(temp.path().join("workspace"), temp.path(), Default::default());
    let discovery = discover_plugins(&options).unwrap();
    assert_eq!(discovery.installed.len(), 2);
    assert_eq!(discovery.enabled.len(), if cfg!(target_os = "macos") { 2 } else { 1 });

    let demo = plugins.join("vibewindow-demo-plugin");
    let mcp: serde_json::Value =
        serde_json::from_slice(&std::fs::read(demo.join(".mcp.json")).unwrap()).unwrap();
    let hooks: serde_json::Value =
        serde_json::from_slice(&std::fs::read(demo.join("hooks/hooks.json")).unwrap()).unwrap();
    let python = if cfg!(windows) { "python" } else { "python3" };
    assert_eq!(mcp["mcpServers"]["vibewindow-demo"]["command"], python);
    assert!(hooks["hooks"].as_array().unwrap().iter().all(|hook| hook["command"] == python));

    set_plugin_enabled(&plugins, name, false, &|_| {}).unwrap();
    seed_bundled_plugins(&plugins).unwrap();
    assert!(plugins.join(format!("{name}.disabled")).is_file());

    let error = remove_installed_plugin(&plugins, name, &|_| panic!("built-in plugin was closed"))
        .unwrap_err();
    assert!(error.to_string().contains("Built-in plugin cannot be deleted"));
    assert!(plugins.join(name).is_dir());
    assert!(plugins.join(format!("{name}.disabled")).is_file());
}

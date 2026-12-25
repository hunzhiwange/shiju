pub use agent_plugins::upgrade::{
    PluginUpgradePreview, prepare_plugin_marketplace_upgrade, prepare_plugin_upgrade,
};
pub fn activate_plugin_upgrade(preview: PluginUpgradePreview) -> anyhow::Result<()> {
    agent_plugins::upgrade::activate_plugin_upgrade(
        preview,
        &super::mcp_connection_sessions::close_plugin,
    )
}

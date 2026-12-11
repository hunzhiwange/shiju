use agent_plugins::{DiscoveredPlugin, PluginPath, audit::resolve_component_path};
use gateway_desktop_settings::{
    DEMO_PLUGIN_ICON_SVG, DEMO_PLUGIN_LOGO_SVG, DesktopPluginArtworkDto,
};
use std::{fs::File, io::Read, path::Path};

pub(super) fn plugin_artwork(plugin: &DiscoveredPlugin) -> Option<DesktopPluginArtworkDto> {
    if plugin.identity.name() != "vibewindow-demo-plugin"
        || plugin.identity.marketplace_name().is_some()
    {
        return None;
    }

    let interface = plugin.manifest.interface.as_ref()?;
    let root = &plugin.manifest.root;
    let demo_icon =
        matches_shipped_svg(root, interface.composer_icon.as_ref(), DEMO_PLUGIN_ICON_SVG);
    let demo_logo = matches_shipped_svg(root, interface.logo.as_ref(), DEMO_PLUGIN_LOGO_SVG);
    (demo_icon || demo_logo).then_some(DesktopPluginArtworkDto { demo_icon, demo_logo })
}

fn matches_shipped_svg(root: &Path, asset: Option<&PluginPath>, shipped: &str) -> bool {
    let Some(asset) =
        asset.and_then(|asset| resolve_component_path(root, "plugin artwork", &asset.raw).ok())
    else {
        return false;
    };
    if !asset.canonical_path.symlink_metadata().is_ok_and(|metadata| metadata.is_file()) {
        return false;
    }

    // SVGs may reference files on the desktop host. Render only the shipped artwork.
    let mut svg = String::new();
    File::open(asset.canonical_path)
        .and_then(|file| file.take(shipped.len() as u64 + 1).read_to_string(&mut svg))
        .is_ok()
        && svg == shipped
}

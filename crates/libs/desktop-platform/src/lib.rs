pub mod menu_actions;
pub mod native_menu;
pub mod desktop_notification;
#[cfg(any(unix, windows))]
pub mod single_instance;
#[cfg(target_os = "macos")]
pub mod deep_links;
#[cfg(target_os = "macos")]
pub mod mcp_link_preview;
#[cfg(target_os = "macos")]
pub mod provider_link_preview;
#[cfg(target_os = "windows")]
pub mod native_crash;

#[cfg(target_os = "macos")]
pub mod window;
pub mod window_backdrop;
#[cfg(windows)]
pub mod windows_title_bar;

#[cfg(not(target_arch = "wasm32"))]
pub mod native_lifecycle;

pub mod subscriptions;
#[cfg(test)]
mod host_module_41_tests;

#[cfg(not(target_arch="wasm32"))]
pub mod acceptance;

pub mod lifecycle;

/// Session links carry an opaque ID only. Routing and access belong to the active gateway.
pub fn session_link_id(url: &str) -> Option<&str> {
    let id = url.strip_prefix("shiju://session/")?;
    (!id.is_empty()
        && id.len() <= 256
        && id.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')))
    .then_some(id)
}

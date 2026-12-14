#[cfg(target_os = "macos")]
mod actions;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "macos")]
pub use crate::app::components::top_bar::menu_actions::NativeMenuAction;
#[cfg(target_os = "macos")]
pub(crate) use actions::{snapshot, resolve_native_menu_action};

#[cfg(target_os = "macos")]
pub(crate) use macos::{install_or_sync, subscription};

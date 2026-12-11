//! Lifecycle recipes and local execution exports.
pub use app_lifecycle::*;
#[cfg(any(unix, windows))]
pub use app_uninstall::local;

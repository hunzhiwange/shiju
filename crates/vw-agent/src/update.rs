pub use app_self_update::{
    check_for_update, desktop_self_update, desktop_self_update_with_progress, fetch_latest_version,
    self_update,
};
pub use desktop_release;
pub use desktop_release::{DesktopInstaller, DesktopRelease, InstallerKind, UpdateSource};
#[cfg(not(target_arch = "wasm32"))]
pub use desktop_release::{download_desktop_installer, fetch_desktop_release};
pub use update_types::{UpdateProgress, current_version};

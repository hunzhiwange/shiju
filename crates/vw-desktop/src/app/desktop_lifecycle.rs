#[cfg(not(target_arch = "wasm32"))]
mod native;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::*;

#[cfg(target_arch = "wasm32")]
pub(crate) fn launch_at_login_enabled() -> bool {
    false
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn read_launch_at_login() -> Result<bool, String> {
    Err("浏览器不支持开机启动".into())
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn close_to_tray_enabled() -> bool {
    false
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn set_launch_at_login(_: bool) -> Result<bool, String> {
    Err("浏览器不支持开机启动".into())
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn save_close_to_tray(_: bool) -> Result<(), String> {
    Err("浏览器不支持系统托盘".into())
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn ensure_tray(_: config_ui::DesktopLocale) -> Result<(), String> {
    Err("浏览器不支持系统托盘".into())
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn remove_tray() {}
#[cfg(target_arch = "wasm32")]
pub(crate) fn poll_tray() -> Vec<crate::app::message::GeneralSettingsMessage> {
    Vec::new()
}

mod window;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use window::recovery::WindowRecovery;
#[cfg(windows)]
pub(crate) use window::windows_title_bar_insets;
#[cfg(not(target_os = "macos"))]
pub(crate) use window::hide_main_window;

pub(crate) mod tray_switch;

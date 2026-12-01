use tao::window::{Fullscreen, WindowBuilder};
use webview_launch::LaunchOptions;
#[cfg(target_os = "macos")]
use tao::platform::macos::WindowBuilderExtMacOS;
#[cfg(target_os = "windows")]
use tao::platform::windows::WindowBuilderExtWindows;

#[cfg(target_os = "macos")]
pub(crate) fn reopen_bundled_desktop(log_path: &std::path::Path) {
    use std::process::{Command, Stdio};

    let Ok(helper) = std::env::current_exe() else {
        return;
    };
    let Some(macos_dir) = helper.parent().filter(|dir| dir.ends_with("Contents/MacOS")) else {
        return;
    };
    let desktop = macos_dir.join("shi-ju");
    let log_path = log_path.to_owned();

    // An argument-free launch wakes the running desktop through its single-instance channel.
    std::thread::spawn(move || {
        match Command::new(desktop)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            Ok(status) if status.success() => {}
            Ok(status) => webview_storage::append_log(&log_path, &format!("desktop reopen exited with {status}")),
            Err(error) => webview_storage::append_log(&log_path, &format!("desktop reopen failed: {error}")),
        }
    });
}

pub(crate) fn window_builder(options: &LaunchOptions, embedded_mode: bool) -> WindowBuilder {
    let mut wb = WindowBuilder::new()
        .with_title(options.window_title.clone())
        .with_visible(false);
    if embedded_mode {
        wb = wb.with_decorations(false).with_always_on_top(true);
        #[cfg(target_os = "macos")]
        {
            wb = wb.with_has_shadow(false);
        }
        #[cfg(target_os = "windows")]
        {
            wb = wb.with_undecorated_shadow(false);
        }
    } else {
        wb = wb.with_fullscreen(Some(Fullscreen::Borderless(None)));
    }

    let size_w = options.width.unwrap_or(1280) as f64;
    let size_h = options.height.unwrap_or(800) as f64;
    wb = wb.with_inner_size(tao::dpi::LogicalSize::new(size_w, size_h));
    if let (Some(px), Some(py)) = (options.pos_x, options.pos_y) {
        wb = wb.with_position(tao::dpi::LogicalPosition::new(px as f64, py as f64));
    }

    wb
}

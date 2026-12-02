use tao::event_loop::EventLoopWindowTarget;
#[cfg(target_os = "macos")]
use tao::platform::macos::WindowBuilderExtMacOS;
#[cfg(target_os = "windows")]
use tao::platform::windows::WindowBuilderExtWindows;
use tao::window::{Fullscreen, Window, WindowBuilder};
use webview_core::events::UserEvent;
use webview_launch::LaunchOptions;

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

pub(crate) fn build_window(
    event_loop: &EventLoopWindowTarget<UserEvent>,
    options: &LaunchOptions,
    embedded_mode: bool,
) -> Result<Window, tao::error::OsError> {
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
    } else if options.shiju_app_set_cookie_stdin {
        wb = wb.with_fullscreen(Some(Fullscreen::Borderless(None)));
    } else if !cfg!(target_os = "macos") {
        wb = wb.with_maximized(true);
    }

    let size_w = options.width.unwrap_or(1280) as f64;
    let size_h = options.height.unwrap_or(800) as f64;
    wb = wb.with_inner_size(tao::dpi::LogicalSize::new(size_w, size_h));
    if let (Some(px), Some(py)) = (options.pos_x, options.pos_y) {
        wb = wb.with_position(tao::dpi::LogicalPosition::new(px as f64, py as f64));
    }

    let window = wb.build(event_loop)?;
    #[cfg(target_os = "macos")]
    if !embedded_mode && !options.shiju_app_set_cookie_stdin {
        use objc2::MainThreadOnly;
        use objc2_app_kit::{NSScreen, NSWindow};
        use tao::platform::macos::WindowExtMacOS;

        // Tao owns this NSWindow and builds it on the main thread.
        let native = unsafe { &*window.ns_window().cast::<NSWindow>() };
        if let Some(screen) = native.screen().or_else(|| NSScreen::mainScreen(native.mtm())) {
            // AppKit's default zoom frame can leave a margin around the window.
            native.setFrame_display(screen.visibleFrame(), false);
        }
    }

    Ok(window)
}

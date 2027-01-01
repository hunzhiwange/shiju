#![cfg_attr(
    target_os = "macos",
    allow(linker_messages, reason = "Apple ld compact unwind size note; rust-lang/rust#159105")
)]
#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
mod macos_file_associations;
#[cfg(windows)]
mod native_crash;

use vw_desktop::{app, fonts};

#[cfg(target_os = "macos")]
use std::io::{BufRead, BufReader, Write};
#[cfg(target_os = "macos")]
use std::os::fd::FromRawFd;
#[cfg(target_os = "macos")]
use std::sync::Once;

#[cfg(not(target_arch = "wasm32"))]
use tracing_subscriber::prelude::*;

const MAIN_WINDOW_SIZE: iced::Size = iced::Size { width: 1720.0, height: 1000.0 };

#[cfg(target_os = "macos")]
const MACOS_IMK_RUN_LOOP_NOISE: &str =
    "error messaging the mach port for IMKCFRunLoopWakeUpReliable";

fn main_window_platform_settings() -> iced::window::settings::PlatformSpecific {
    #[cfg(target_os = "macos")]
    {
        iced::window::settings::PlatformSpecific {
            title_hidden: true,
            titlebar_transparent: true,
            fullsize_content_view: true,
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        iced::window::settings::PlatformSpecific::default()
    }
}

fn main_window_settings() -> iced::window::Settings {
    let window = iced::window::Settings {
        size: MAIN_WINDOW_SIZE,
        #[cfg(not(target_arch = "wasm32"))]
        min_size: Some(iced::Size::new(420.0, 480.0)),
        maximized: cfg!(all(not(target_arch = "wasm32"), not(target_os = "macos"), not(windows))),
        position: iced::window::Position::Centered,
        transparent: cfg!(any(target_os = "macos", windows)),
        platform_specific: main_window_platform_settings(),
        exit_on_close_request: false,
        visible: !cfg!(windows),
        ..Default::default()
    };

    #[cfg(target_arch = "wasm32")]
    let window = {
        let mut window = window;
        window.platform_specific.target = Some("vibe-window-app-container".to_string());
        window
    };

    window
}

#[cfg(not(target_arch = "wasm32"))]
fn configure_native_graphics_backend() {
    #[cfg(windows)]
    {
        unsafe {
            std::env::set_var("ICED_BACKEND", "wgpu");
            std::env::set_var("WGPU_BACKEND", "dx12");
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn init_native_tracing() {
    let terminal_filter = native_tracing_filter();
    let file_filter = native_tracing_filter();
    let runtime_log_dir = runtime_log::default_runtime_log_dir();
    if let Err(err) = runtime_log::ensure_runtime_log_dir(&runtime_log_dir) {
        eprintln!("failed to create runtime log directory {}: {err}", runtime_log_dir.display());
    }

    let terminal_layer = tracing_subscriber::fmt::layer().with_filter(terminal_filter);
    let file_layer = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(runtime_log::RuntimeLogMakeWriter::new(runtime_log_dir))
        .with_filter(file_filter);
    let subscriber = tracing_subscriber::registry().with(terminal_layer).with(file_layer);
    tracing::subscriber::set_global_default(subscriber).expect("setting default subscriber failed");
    let previous_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(target: "vw_desktop", "desktop panic: {info}");
        previous_hook(info);
    }));
    #[cfg(windows)]
    if let Err(error) = native_crash::install(&runtime_log::default_runtime_log_dir()) {
        tracing::warn!(target: "vw_desktop", %error, "failed to install native crash diagnostics");
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn native_tracing_filter() -> tracing_subscriber::EnvFilter {
    tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        tracing_subscriber::EnvFilter::new(
            "info,rmcp=warn,iced_winit=error,iced_futures::subscription::tracker=error",
        )
    })
}

#[cfg(target_os = "macos")]
fn should_suppress_native_stderr_line(line: &str) -> bool {
    line.contains(MACOS_IMK_RUN_LOOP_NOISE)
}

#[cfg(target_os = "macos")]
fn install_macos_native_stderr_filter() {
    static INSTALL: Once = Once::new();

    INSTALL.call_once(|| {
        let mut pipe_fds = [-1; 2];
        let result = unsafe { libc::pipe(pipe_fds.as_mut_ptr()) };
        if result != 0 {
            return;
        }

        let read_fd = pipe_fds[0];
        let write_fd = pipe_fds[1];
        let original_stderr = unsafe { libc::dup(libc::STDERR_FILENO) };
        if original_stderr < 0 {
            unsafe {
                libc::close(read_fd);
                libc::close(write_fd);
            }
            return;
        }

        let dup_result = unsafe { libc::dup2(write_fd, libc::STDERR_FILENO) };
        unsafe { libc::close(write_fd) };
        if dup_result < 0 {
            unsafe {
                libc::close(read_fd);
                libc::close(original_stderr);
            }
            return;
        }

        std::thread::spawn(move || {
            let reader = unsafe { std::fs::File::from_raw_fd(read_fd) };
            let mut writer = unsafe { std::fs::File::from_raw_fd(original_stderr) };

            for line in BufReader::new(reader).lines() {
                let Ok(line) = line else {
                    break;
                };
                if should_suppress_native_stderr_line(&line) {
                    continue;
                }
                let _ = writeln!(writer, "{line}");
                let _ = writer.flush();
            }
        });
    });
}

fn default_font() -> iced::Font {
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    {
        iced::Font::with_name(fonts::ui_font_name())
    }

    #[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
    {
        iced::Font::with_name("JetBrains Mono")
    }
}

fn iced_settings() -> iced::Settings {
    iced::Settings { default_font: default_font(), fonts: fonts::load_all(), ..Default::default() }
}

fn boot_app() -> (app::WindowHost, iced::Task<app::Message>) {
    #[cfg(target_os = "macos")]
    app::deep_links::install_application_delegate_handlers();

    let (mut app, startup_task) = app::App::new();
    let (main_window_id, main_window_task) = iced::window::open(main_window_settings());

    #[cfg(target_arch = "wasm32")]
    {
        app.register_window_ids(main_window_id, None);

        return (
            app::WindowHost::new(app),
            iced::Task::batch([startup_task, main_window_task.map(|_| app::Message::None)]),
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        app.register_window_ids(main_window_id, None);
        let backdrop_task = app.apply_native_backdrop_to_window(main_window_id);

        #[cfg(windows)]
        let prepare_window = app::App::prepare_windows_main_window(main_window_id);
        #[cfg(not(windows))]
        let prepare_window = app.restore_main_window_state();
        (
            app::WindowHost::new(app),
            iced::Task::batch([
                startup_task,
                main_window_task.discard().chain(prepare_window).chain(backdrop_task),
            ]),
        )
    }
}

#[cfg(target_os = "macos")]
fn raise_desktop_open_file_limit() {
    // All windows share the descriptor budget for PTYs, event loops and sockets.
    let mut limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: limit is valid writable storage for the current process's limits.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) } != 0 {
        tracing::warn!(error = %std::io::Error::last_os_error(), "could not read desktop open-file limit");
        return;
    }
    let target = limit.rlim_max.min(65_536);
    if target > limit.rlim_cur {
        limit.rlim_cur = target;
        // SAFETY: preserve the hard limit and only raise the process soft limit.
        if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) } != 0 {
            tracing::warn!(error = %std::io::Error::last_os_error(), "could not raise desktop open-file limit");
        }
    }
}

pub fn main() -> iced::Result {
    #[cfg(target_os = "macos")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == config_runtime_paths::INSTALL_COMPUTER_USE_ARG)
    {
        match desktop_config::config_cli_bootstrap::install_computer_use_from_bundle() {
            Ok(path) => println!("已安装 {}。请在电脑操控设置中刷新状态。", path.display()),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    #[cfg(not(target_arch = "wasm32"))]
    configure_native_graphics_backend();
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(result) = vw_desktop::desktop_update_helper::run_if_requested() {
        if let Err(error) = result {
            eprintln!("{error:#}");
            std::process::exit(1);
        }
        return Ok(());
    }

    #[cfg(any(unix, windows))]
    let _instance = match app::single_instance::acquire_or_forward() {
        Ok(Some(guard)) => guard,
        Ok(None) => return Ok(()),
        Err(error) => {
            eprintln!("无法启动识矩单实例：{error}");
            std::process::exit(1);
        }
    };

    #[cfg(target_arch = "wasm32")]
    {
        console_log::init().expect("Initialize logger");
        std::panic::set_hook(Box::new(console_error_panic_hook::hook));
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        #[cfg(target_os = "macos")]
        install_macos_native_stderr_filter();

        init_native_tracing();
        #[cfg(target_os = "macos")]
        raise_desktop_open_file_limit();
        #[cfg(windows)]
        tracing::info!(target: "vw_desktop", "Windows renderer forced: ICED_BACKEND=wgpu WGPU_BACKEND=dx12");
    }

    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    fonts::configure_ui_fonts();
    #[cfg(target_os = "macos")]
    app::deep_links::install_url_handler();
    #[cfg(target_os = "macos")]
    macos_file_associations::prune_packaging_registrations();

    let result = iced::daemon(boot_app, app::WindowHost::update, app::WindowHost::view_window)
        .title(app::WindowHost::title_for_window)
        .theme(app::WindowHost::theme_for_window)
        .style(app::WindowHost::window_style)
        .subscription(app::WindowHost::subscription)
        .settings(iced_settings())
        .run();
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(error) = &result {
        tracing::error!(target: "vw_desktop", ?error, "desktop event loop failed");
    }
    result
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod main_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "app/components/archived_chats_window_tests.rs"]
mod archived_chats_window_tests;

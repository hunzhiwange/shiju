use webview_browser_views::{build_content_view, build_toolbar_view};
use webview_external_protocol::dialog::show_error_dialog;

use webview_core::events::UserEvent;
use webview_init_script::build_init_script;
use webview_launch::{DEFAULT_TARGET, default_window_title, launch_log_summary, parse_launch_options};
use webview_local_content::{StartTarget, normalize_url, percent_encode_url_path, resolve_target};

use webview_storage::{append_log, webview_data_dir};

use webview_runtime_cookie::{
    read_shiju_app_set_cookie_for_target, runtime_cookie, runtime_cookie_headers,
};

pub(crate) const SAFARI_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.3 Safari/605.1.15";

pub fn run(args: Vec<String>) {
    #[cfg(all(unix, not(target_os = "macos")))]
    use gtk::prelude::*;
    use std::io;
    use std::time::{Duration, Instant};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    #[cfg(all(unix, not(target_os = "macos")))]
    use tao::platform::unix::WindowExtUnix;
    use wry::WebContext;

    use webview_external_protocol::ExternalProtocols;
    use webview_toolbar::window_regions;

    let launch_args = args.get(1..).unwrap_or_default();
    let locale = webview_launch::launch_locale(launch_args);
    let target = normalize_url(args.first().map(String::as_str).unwrap_or(DEFAULT_TARGET));
    let i18n = desktop_i18n::I18n::new(locale);
    let dialog_i18n = std::rc::Rc::new(std::cell::Cell::new(i18n));
    let options = parse_launch_options(launch_args);
    let shiju_app_set_cookie = if options.shiju_app_set_cookie_stdin {
        let stdin = io::stdin();
        match read_shiju_app_set_cookie_for_target(&target, &mut stdin.lock()) {
            Ok(set_cookie) => Some(set_cookie),
            Err(error) => {
                show_error_dialog("VibeWindow WebView", &error.to_string());
                return;
            }
        }
    } else {
        None
    };
    let (url, local_root) = match resolve_target(&target) {
        StartTarget::Url(url) => (url, None),
        StartTarget::LocalDir { root, entry } => {
            let entry = percent_encode_url_path(&entry);
            (format!("vibe://localhost{entry}"), Some(root))
        }
    };

    let embedded_mode = options.mode == "embedded";
    let read_only_address = options.shiju_app_set_cookie_stdin;
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    let event_loop = {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        let mut event_loop = event_loop;
        if embedded_mode {
            event_loop.set_activation_policy(ActivationPolicy::Accessory);
            event_loop.set_activate_ignoring_other_apps(false);
        }
        event_loop
    };
    let proxy = event_loop.create_proxy();
    #[cfg(target_os = "macos")]
    webview_native_menu::install_edit_menu(proxy.clone(), &url, locale);
    crate::control_pipe::spawn(&proxy, embedded_mode || read_only_address);

    let data_path = webview_data_dir();
    let log_path = data_path.join("vw-webview.log");
    {
        let log_path_for_panic = log_path.clone();
        std::panic::set_hook(Box::new(move |info| {
            append_log(&log_path_for_panic, &format!("panic: {info}"));
        }));
    }

    if let Err(e) = std::fs::create_dir_all(&data_path) {
        eprintln!("Failed to create data directory: {e}");
        append_log(&log_path, &format!("Failed to create data directory: {e}"));
    } else {
        println!("WebView data path: {data_path:?}");
        append_log(&log_path, &format!("WebView data path: {data_path:?}"));
    }
    append_log(&log_path, &launch_log_summary(&target, &options));

    let window = match crate::launch::build_window(&event_loop, &options, embedded_mode) {
        Ok(w) => w,
        Err(e) => {
            let msg = format!("Failed to create window: {e:?}\nLog: {log_path:?}");
            append_log(&log_path, &msg);
            show_error_dialog("VibeWindow WebView", &msg);
            return;
        }
    };

    let init_script = match build_init_script(&data_path, &options.cookies_json, SAFARI_USER_AGENT)
    {
        Ok(script) => script,
        Err(e) => {
            let msg = format!("Failed to build initialization script: {e}\nLog: {log_path:?}");
            append_log(&log_path, &msg);
            show_error_dialog("VibeWindow WebView", &msg);
            return;
        }
    };

    let logical_size = window.inner_size().to_logical::<u32>(window.scale_factor());
    let (toolbar_region, content_region) =
        window_regions(logical_size.width, logical_size.height, !embedded_mode);

    let toolbar_webview = if let Some(region) = toolbar_region {
        let toolbar_result =
            build_toolbar_view(&window, region, read_only_address, &proxy, locale);

        let toolbar = match toolbar_result {
            Ok(toolbar) => toolbar,
            Err(error) => {
                let msg = format!("WebView toolbar build error: {error:?}\nLog: {log_path:?}");
                append_log(&log_path, &msg);
                show_error_dialog("VibeWindow WebView", &msg);
                return;
            }
        };
        Some(toolbar)
    } else {
        None
    };

    let mut web_context = WebContext::new(Some(data_path.clone()));

    let initial_url = shiju_app_set_cookie.is_none().then_some(url.as_str());

    let external = ExternalProtocols::default();
    let download_proxy = proxy.clone();
    let downloads = webview_downloads::Downloads::new(log_path.clone(), move |success| {
        let _ = download_proxy.send_event(UserEvent::DownloadFinished(success));
    });
    let popups = webview_popup::PopupWindows::new(dialog_i18n.clone(),
        proxy.clone(),
        log_path.clone(),
        external.clone(),
        #[cfg(any(target_os = "macos", windows))]
        downloads.clone(),
        default_window_title(locale),
        #[cfg(target_os = "macos")]
        SAFARI_USER_AGENT,
        #[cfg(windows)]
        &window,
    );
    let webview_result = build_content_view(
        &window,
        &mut web_context,
        (initial_url, &init_script),
        #[cfg(target_os = "macos")]
        SAFARI_USER_AGENT,
        local_root.clone(),
        !embedded_mode,
        content_region,
        &proxy,
        &popups,
    );
    let webview = match webview_result {
        Ok(w) => w,
        Err(e) => {
            let msg = format!(
                "WebView build error: {e:?}\nLog: {log_path:?}\nHint: install Microsoft Edge WebView2 Runtime (Evergreen x64)."
            );
            append_log(&log_path, &msg);
            show_error_dialog("VibeWindow WebView", &msg);
            return;
        }
    };

    #[cfg(target_os = "macos")]
    if embedded_mode && local_root.is_none() && let Some(target) = initial_url {
        crate::macos_passwords::install(&webview, dialog_i18n.clone());
        if webview.load_url(target).is_err() {
            show_error_dialog("VibeWindow WebView", i18n.__("无法打开网页"));
            return;
        }
    }

    #[cfg(windows)]
    if webview_external_protocol::block_native_external_launches(&webview, local_root.is_some()).is_err() {
        show_error_dialog("VibeWindow WebView", i18n.__("无法安装外部协议保护。"));
        return;
    }
    #[cfg(windows)]
    {
        webview_browser_views::install_find_shortcut(&webview, &proxy);
        if let Some(toolbar) = &toolbar_webview {
            webview_browser_views::install_find_shortcut(toolbar, &proxy);
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        webview_media_permissions::install(
            dialog_i18n.clone(),
            &webview,
            window.gtk_window().upcast_ref(),
        );
        crate::gtk_hover::install(&webview);
        webview_downloads::install_gtk(&webview, downloads);
    }

    #[cfg(target_os = "macos")]
    let attachment_delegate = webview_downloads::enable_attachments(&webview, downloads);

    #[cfg(target_os = "macos")]
    let content_hover = crate::macos_hover::ContentHover::install(&webview, proxy.clone());
    #[cfg(target_os = "windows")]
    let mut content_hover = webview_browser_views::ContentHover::default();

    if let Some(set_cookie) = shiju_app_set_cookie.as_deref() {
        #[cfg(target_os = "macos")]
        crate::macos_http_links::install(&webview, proxy.clone());

        let cookie = match runtime_cookie(set_cookie) {
            Ok(cookie) => cookie,
            Err(error) => {
                show_error_dialog("VibeWindow WebView", i18n.__(error));
                return;
            }
        };
        let headers = match runtime_cookie_headers(&cookie) {
            Ok(headers) => headers,
            Err(error) => {
                show_error_dialog("VibeWindow WebView", i18n.__(error));
                return;
            }
        };
        if let Err(error) = webview.set_cookie(&cookie) {
            let msg = i18n.sprintf("设置识矩应用浏览器会话失败: %s", &[error.to_string().into()]);
            append_log(&log_path, &msg);
            show_error_dialog("VibeWindow WebView", &msg);
            return;
        }
        if let Err(error) = webview.load_url_with_headers(&url, headers) {
            let msg = i18n.sprintf("加载识矩应用失败: %s", &[error.to_string().into()]);
            append_log(&log_path, &msg);
            show_error_dialog("VibeWindow WebView", &msg);
            return;
        }
    } else if !embedded_mode {
        crate::window_events::set_window_visible(&window, &webview, true);
    }

    #[cfg(target_os = "macos")]
    let embedded_visibility = embedded_mode.then(|| {
        crate::macos_visibility::EmbeddedVisibility::new(proxy.clone(), read_only_address)
    });
    let mut events = crate::window_events::BrowserEvents {
        page_find: crate::page_find::PageFind::new(!embedded_mode, locale),
        downloads_page: crate::downloads::Page::default(),
        window, webview, toolbar_webview, popups, external, proxy, dialog_i18n, locale,
        embedded_mode, read_only_address, current_url: url, browser_cleared: false,
        #[cfg(not(target_os = "macos"))]
        focused_window: None,
        #[cfg(target_os = "macos")]
        embedded_visibility,
        pending_visibility: read_only_address.then_some(!embedded_mode),
    };
    let startup_deadline = Instant::now() + Duration::from_secs(30);
    event_loop.run(move |event, _, control_flow| {
        let _web_context = &web_context;
        #[cfg(target_os = "macos")]
        let _attachment_delegate = &attachment_delegate;
        #[cfg(target_os = "macos")]
        let _content_hover = &content_hover;
        #[cfg(target_os = "macos")]
        if matches!(&event, tao::event::Event::Reopen { has_visible_windows: false, .. }) {
            crate::launch::reopen_bundled_desktop(&log_path);
        }
        events.handle(event, control_flow);
        if *control_flow != ControlFlow::Exit {
            *control_flow = if events.pending_visibility.is_none() {
                ControlFlow::Wait
            } else if Instant::now() < startup_deadline {
                ControlFlow::WaitUntil(startup_deadline)
            } else {
                append_log(&log_path, "Shiju app initial page load timed out");
                if !embedded_mode {
                    show_error_dialog("VibeWindow WebView", i18n.__("应用预览已停止，请重新打开应用"));
                }
                ControlFlow::Exit
            };
            #[cfg(target_os = "macos")]
            if let Some(deadline) = crate::macos_passwords::expire_requests() {
                *control_flow = match *control_flow {
                    ControlFlow::Wait => ControlFlow::WaitUntil(deadline),
                    ControlFlow::WaitUntil(previous) => ControlFlow::WaitUntil(previous.min(deadline)),
                    other => other,
                };
            }
            #[cfg(target_os = "windows")]
            if !events.downloads_page.active()
                && let Some(hover_check) = content_hover.update(&events.window, &events.webview)
            {
                *control_flow = match *control_flow {
                    ControlFlow::Wait => ControlFlow::WaitUntil(hover_check),
                    ControlFlow::WaitUntil(deadline) => {
                        ControlFlow::WaitUntil(deadline.min(hover_check))
                    }
                    other => other,
                };
            }
        }
    });
}

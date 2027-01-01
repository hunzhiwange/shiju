use tao::event::{ElementState, Event, WindowEvent};
use tao::event_loop::ControlFlow;
use tao::keyboard::Key;
use tao::window::{Fullscreen, Window};
use webview_browser_views::to_wry_rect;
use webview_core::events::{DownloadsEvent, UserEvent};
use webview_core::navigation::{ExternalTarget, is_safe_navigation_url};
use webview_launch::DEFAULT_TARGET;
use webview_toolbar::{toolbar_address_script, window_regions};

#[cfg(all(unix, not(target_os = "macos")))]
use {gtk::prelude::*, tao::platform::unix::WindowExtUnix};

pub(crate) fn set_window_visible(window: &Window, webview: &wry::WebView, visible: bool) {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let native = window.gtk_window();
        if visible {
            native.show_all();
            native.present();
        } else {
            native.hide();
        }
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    window.set_visible(visible);
    if visible {
        let _ = webview.focus();
    }
}

pub(crate) struct BrowserEvents {
    pub(crate) page_find: crate::page_find::PageFind,
    pub(crate) downloads_page: crate::downloads::Page,
    pub(crate) window: Window,
    pub(crate) webview: wry::WebView,
    pub(crate) toolbar_webview: Option<wry::WebView>,
    pub(crate) popups: std::rc::Rc<webview_popup::PopupWindows>,
    pub(crate) external: webview_external_protocol::ExternalProtocols,
    pub(crate) proxy: tao::event_loop::EventLoopProxy<UserEvent>,
    pub(crate) embedded_mode: bool,
    #[cfg(not(target_os = "macos"))]
    pub(crate) focused_window: Option<tao::window::WindowId>,
    #[cfg(target_os = "macos")]
    pub(crate) embedded_visibility: Option<crate::macos_visibility::EmbeddedVisibility>,
    pub(crate) read_only_address: bool,
    pub(crate) current_url: String,
    pub(crate) browser_cleared: bool,
    pub(crate) dialog_i18n: std::rc::Rc<std::cell::Cell<desktop_i18n::I18n>>,
    pub(crate) locale: config_ui::DesktopLocale,
    pub(crate) pending_visibility: Option<bool>,
}
impl BrowserEvents {
    pub(crate) fn handle(&mut self, event: Event<'_, UserEvent>, control_flow: &mut ControlFlow) {
        let Self {
            page_find,
            downloads_page,
            window,
            webview,
            toolbar_webview,
            popups,
            external,
            proxy,
            embedded_mode,
            #[cfg(not(target_os = "macos"))]
            focused_window,
            #[cfg(target_os = "macos")]
            embedded_visibility,
            read_only_address,
            current_url,
            browser_cleared,
            dialog_i18n,
            locale,
            pending_visibility,
        } = self;
        #[cfg(target_os = "macos")]
        match &event {
            Event::UserEvent(UserEvent::BrowserVault(response)) => {
                crate::macos_passwords::receive(response);
                return;
            }
            Event::UserEvent(UserEvent::SetBrowserGroup(pids)) => {
                if let Some(visibility) = embedded_visibility {
                    visibility.set_browser_group(window, webview, pids);
                }
                return;
            }
            Event::UserEvent(UserEvent::FrontmostApplicationChanged) => {
                if let Some(visibility) = embedded_visibility {
                    visibility.sync(window, webview);
                }
                return;
            }
            Event::UserEvent(UserEvent::ContentPointerEntered) => {
                if !downloads_page.active() {
                    crate::macos_hover::focus_hovered(window, webview, embedded_visibility.as_mut());
                }
                return;
            }
            _ => {}
        }

        #[allow(unused_mut)]
        let mut set_visible = |visible, focus_view: &wry::WebView| {
            #[cfg(target_os = "macos")]
            if let Some(visibility) = embedded_visibility {
                visibility.set_requested(window, focus_view, visible);
                return;
            }
            set_window_visible(window, focus_view, visible);
        };
        match event {
            Event::UserEvent(UserEvent::Back | UserEvent::Downloads(DownloadsEvent::Close))
                if downloads_page.active() =>
            {
                downloads_page.hide(webview);
                sync_downloads_button(toolbar_webview.as_ref(), false);
            }
            Event::UserEvent(UserEvent::OpenDownloads) if downloads_page.active() => {
                downloads_page.focus();
                downloads_page.request_refresh();
            }
            Event::UserEvent(UserEvent::OpenDownloads) if toolbar_webview.is_some() => {
                page_find.hide(webview);
                if downloads_page.show(window, webview, proxy).is_ok() {
                    sync_downloads_button(toolbar_webview.as_ref(), true);
                } else {
                    webview_external_protocol::dialog::show_error_dialog(
                        dialog_i18n.get().__("下载记录"),
                        dialog_i18n.get().__("无法打开下载记录"),
                    );
                }
            }
            Event::UserEvent(UserEvent::Downloads(DownloadsEvent::Refresh)) => downloads_page.refresh(*locale),
            Event::UserEvent(UserEvent::Downloads(action)) => downloads_page.handle(action, *locale),
            Event::UserEvent(UserEvent::DownloadFinished(success)) => {
                downloads_page.request_refresh();
                if *embedded_mode {
                    crate::control_pipe::emit_download_finished(success);
                }
                if let Some(toolbar) = toolbar_webview.as_ref() {
                    let i18n = dialog_i18n.get();
                    let label = i18n.__(if success { "下载完成" } else { "文件下载失败" });
                    if let Ok(script) = webview_toolbar::toolbar_download_script(label) {
                        let _ = toolbar.evaluate_script(&script);
                    }
                }
            }
            Event::UserEvent(UserEvent::PageFind(event)) if !downloads_page.active() => {
                page_find.handle(event, window, webview, proxy);
            }
            Event::UserEvent(UserEvent::SetLocale(new_locale)) => {
                *locale = new_locale;
                dialog_i18n.set(desktop_i18n::I18n::new(new_locale));
                page_find.set_locale(new_locale);
                downloads_page.request_refresh();
                if let Some(toolbar) = toolbar_webview.as_ref()
                    && let Ok(script) = webview_toolbar::toolbar_locale_script(new_locale)
                {
                    let _ = toolbar.evaluate_script(&script);
                }
                #[cfg(target_os = "macos")]
                webview_native_menu::install_edit_menu(proxy.clone(), current_url, new_locale);
            }
            Event::UserEvent(UserEvent::Resize(w, h)) => {
                window.set_inner_size(tao::dpi::LogicalSize::new(w as f64, h as f64));
            }
            Event::UserEvent(UserEvent::Move(x, y)) => {
                window.set_outer_position(tao::dpi::LogicalPosition::new(x as f64, y as f64));
            }
            Event::UserEvent(UserEvent::OpenUrl(u)) if !*read_only_address => {
                if is_safe_navigation_url(&u) {
                    if downloads_page.active() {
                        downloads_page.hide(webview);
                        sync_downloads_button(toolbar_webview.as_ref(), false);
                    }
                    *browser_cleared = false;
                    let _ = webview.load_url(&u);
                } else if let Some(target) = ExternalTarget::parse(&u) {
                    external.request(target, None, proxy);
                    if let Some(toolbar) = toolbar_webview.as_ref()
                        && let Ok(script) = toolbar_address_script(current_url)
                    {
                        let _ = toolbar.evaluate_script(&script);
                    }
                }
            }
            Event::UserEvent(UserEvent::PopupClosed(id)) => popups.close(id),
            Event::UserEvent(UserEvent::OpenCurrentExternal) => {
                if let Ok(url) = webview.url()
                    && is_safe_navigation_url(&url)
                {
                    let _ = proxy.send_event(UserEvent::OpenExternal(url));
                } else {
                    webview_external_protocol::show_browser_open_error(dialog_i18n.get(), window);
                }
            }
            Event::UserEvent(UserEvent::OpenExternal(u)) => {
                if is_safe_navigation_url(&u) {
                    if open::that(u).is_err() {
                        webview_external_protocol::show_browser_open_error(dialog_i18n.get(), window);
                    }
                } else if let Some(target) = ExternalTarget::parse(&u) {
                    external.request(target, None, proxy);
                    if let Some(toolbar) = toolbar_webview.as_ref()
                        && let Ok(script) = toolbar_address_script(current_url)
                    {
                        let _ = toolbar.evaluate_script(&script);
                    }
                }
            }
            Event::UserEvent(UserEvent::ConfirmExternal) => {
                if let Some((target, popup, confirmation)) = external.take() {
                    if let Some(id) = popup {
                        popups.show_external_confirmation(id, target, confirmation);
                    } else if let Some(parent) = webview_external_protocol::main_dialog_parent(window) {
                        webview_external_protocol::show_confirmation(dialog_i18n.get(), parent, target, confirmation);
                    }
                }
            }
            Event::UserEvent(UserEvent::NavigationChanged(u)) => {
                if *browser_cleared {
                    current_url.clear();
                } else {
                    current_url.clone_from(&u);
                    if *embedded_mode && !*read_only_address {
                        crate::control_pipe::emit_navigation_url(&u);
                    }
                    if let Some(toolbar) = toolbar_webview.as_ref()
                        && let Ok(script) = toolbar_address_script(&u)
                    {
                        let _ = toolbar.evaluate_script(&script);
                    }
                }
                #[cfg(target_os = "macos")]
                webview_native_menu::set_current_url(current_url);
            }
            Event::UserEvent(UserEvent::DocumentTitleChanged(title))
                if *embedded_mode && !*read_only_address && !*browser_cleared
                    && webview.url().is_ok_and(|url| is_safe_navigation_url(&url)) =>
            {
                crate::control_pipe::emit_document_title(&title);
            }
            Event::UserEvent(UserEvent::ToolbarReady) => {
                if let Some(toolbar) = toolbar_webview.as_ref()
                    && let Ok(script) = toolbar_address_script(current_url)
                {
                    let _ = toolbar.evaluate_script(&script);
                }
                sync_downloads_button(toolbar_webview.as_ref(), downloads_page.active());
            }
            Event::UserEvent(UserEvent::ContentLoaded) => {
                if let Some(visible) = pending_visibility.take() {
                    if visible {
                        set_visible(true, webview);
                    }
                    if *embedded_mode {
                        crate::control_pipe::emit_content_ready();
                    }
                }
            }
            Event::UserEvent(UserEvent::Back) => {
                if !*browser_cleared {
                    let _ = webview.evaluate_script("history.back()");
                }
            }
            Event::UserEvent(UserEvent::Forward) => {
                if !*browser_cleared && !downloads_page.active() {
                    let _ = webview.evaluate_script("history.forward()");
                }
            }
            Event::UserEvent(UserEvent::Reload) => {
                if downloads_page.active() {
                    downloads_page.request_refresh();
                } else if !*browser_cleared && pending_visibility.is_none() {
                    let _ = webview.reload();
                }
            }
            Event::UserEvent(UserEvent::SetAlwaysOnTop(always_on_top)) => {
                window.set_always_on_top(always_on_top);
            }
            Event::UserEvent(event @ (UserEvent::Show | UserEvent::Hide)) => {
                let visible = matches!(event, UserEvent::Show);
                if !visible {
                    page_find.hide(webview);
                }
                if pending_visibility.is_some() {
                    *pending_visibility = Some(visible);
                } else {
                    set_visible(visible, downloads_page.visible_view().unwrap_or(webview));
                }
            }
            Event::UserEvent(UserEvent::Close) => {
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent { window_id, event: WindowEvent::Focused(true), .. }
                if window_id == window.id() && downloads_page.active() =>
            {
                downloads_page.focus();
            }
            Event::WindowEvent { window_id, event: WindowEvent::Focused(true), .. }
                if window_id == window.id() && *read_only_address && !*embedded_mode
                    && !page_find.is_open() =>
            {
                let _ = webview.focus();
            }
            #[cfg(not(target_os = "macos"))]
            Event::WindowEvent { window_id, event: WindowEvent::Focused(true), .. }
                if *embedded_mode =>
            {
                if window_id == window.id() && window.is_visible() && !page_find.is_open() {
                    let _ = webview.focus();
                }
                if focused_window.replace(window_id).is_none() {
                    crate::control_pipe::emit_focus(true);
                }
            }
            #[cfg(not(target_os = "macos"))]
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Focused(false) | WindowEvent::Destroyed,
                ..
            } if *embedded_mode && *focused_window == Some(window_id) => {
                *focused_window = None;
                crate::control_pipe::emit_focus(false);
            }
            Event::UserEvent(UserEvent::ClearBrowser) if !*read_only_address => {
                if downloads_page.active() {
                    downloads_page.hide(webview);
                    sync_downloads_button(toolbar_webview.as_ref(), false);
                    return;
                }
                *browser_cleared = true;
                current_url.clear();
                #[cfg(target_os = "macos")]
                webview_native_menu::set_current_url("");
                let _ = webview.load_url(DEFAULT_TARGET);
                if let Some(toolbar) = toolbar_webview.as_ref()
                    && let Ok(script) = toolbar_address_script("")
                {
                    let _ = toolbar.evaluate_script(&script);
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::Resized(size), .. }
                if window_id == window.id() =>
            {
                if let Some(toolbar) = toolbar_webview.as_ref() {
                    let size = size.to_logical::<u32>(window.scale_factor());
                    let (toolbar_region, content_region) =
                        window_regions(size.width, size.height, !*embedded_mode);
                    if let Some(region) = toolbar_region {
                        let _ = toolbar.set_bounds(to_wry_rect(region));
                    }
                    let _ = webview.set_bounds(to_wry_rect(content_region));
                    downloads_page.resize(content_region);
                }
                page_find.resize(window);
            }
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. }
                if window_id == window.id() =>
            {
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent { window_id, event: WindowEvent::KeyboardInput { event, .. }, .. }
                if window_id == window.id() && !*embedded_mode
                    && event.state == ElementState::Pressed && !event.repeat
                    && event.logical_key == Key::F11 =>
            {
                window.set_fullscreen(
                    window.fullscreen().is_none().then_some(Fullscreen::Borderless(None)),
                );
            }
            _ => (),
        }
    }
}

fn sync_downloads_button(toolbar: Option<&wry::WebView>, selected: bool) {
    if let Some(toolbar) = toolbar {
        let _ = toolbar.evaluate_script(&format!("window.VibeWindowToolbar?.selectDownloads({selected});"));
    }
}

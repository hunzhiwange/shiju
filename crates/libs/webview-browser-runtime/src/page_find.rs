use config_ui::DesktopLocale;
use tao::{event_loop::EventLoopProxy, window::Window};
use webview_core::events::{PageFindEvent, UserEvent};
use webview_toolbar::{
    PAGE_FIND_BAR_HTML, page_find_labels_script, page_find_query_script, page_find_reset_bar_script,
};
use wry::{WebView, WebViewBuilder};

#[cfg(windows)]
use webview_browser_views::is_browser_window_active;

const BAR_HEIGHT: u32 = 40;
#[cfg(not(all(unix, not(target_os = "macos"))))]
const BAR_WIDTH: u32 = 384;

pub(crate) struct PageFind {
    bar: Option<WebView>,
    with_toolbar: bool,
    locale: DesktopLocale,
    ready: bool,
    open: bool,
    query: String,
    revision: u32,
}

impl PageFind {
    pub(crate) fn new(with_toolbar: bool, locale: DesktopLocale) -> Self {
        Self {
            bar: None,
            with_toolbar,
            locale,
            ready: false,
            open: false,
            query: String::new(),
            revision: 0,
        }
    }

    pub(crate) fn handle(
        &mut self,
        event: PageFindEvent,
        window: &Window,
        content: &WebView,
        proxy: &EventLoopProxy<UserEvent>,
    ) {
        match event {
            PageFindEvent::Open if is_browser_window_active(window) && window.is_visible() => {
                self.show(window, content, proxy);
            }
            PageFindEvent::OpenFromHost if window.is_visible() => {
                #[cfg(not(target_os = "macos"))]
                window.set_focus();
                self.show(window, content, proxy);
            }
            PageFindEvent::BarReady => {
                self.ready = true;
                self.set_locale(self.locale);
                if self.open {
                    self.show_bar();
                }
            }
            PageFindEvent::DocumentReady if self.open => self.refresh(content),
            PageFindEvent::Query(query) if self.open && query != self.query => {
                self.query = query;
                self.refresh(content);
            }
            PageFindEvent::Step(backwards) if self.open => {
                let _ =
                    content.evaluate_script(&format!("window.ShijuPageFind?.step({backwards});"));
            }
            PageFindEvent::Close if self.open => {
                self.hide(content);
                let _ = content.focus();
            }
            PageFindEvent::Result { revision, current, total }
                if self.open && self.revision == revision =>
            {
                if let Some(bar) = &self.bar {
                    let _ = bar.evaluate_script(&format!(
                        "window.ShijuFindBar?.update({current}, {total});"
                    ));
                }
            }
            _ => {}
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn set_locale(&mut self, locale: DesktopLocale) {
        self.locale = locale;
        if self.ready
            && let Some(bar) = &self.bar
            && let Ok(script) = page_find_labels_script(locale)
        {
            let _ = bar.evaluate_script(&script);
        }
    }

    pub(crate) fn hide(&mut self, content: &WebView) {
        if !std::mem::take(&mut self.open) {
            return;
        }
        if let Some(bar) = &self.bar {
            set_visible(bar, false);
            if let Ok(script) = page_find_reset_bar_script(&self.query) {
                let _ = bar.evaluate_script(&script);
            }
        }
        let _ = content.evaluate_script("window.ShijuPageFind?.clear();");
    }

    pub(crate) fn resize(&self, _window: &Window) {
        #[cfg(not(all(unix, not(target_os = "macos"))))]
        if let Some(bar) = &self.bar {
            let _ = bar.set_bounds(bar_bounds(_window, self.with_toolbar));
        }
    }

    fn show(&mut self, window: &Window, content: &WebView, proxy: &EventLoopProxy<UserEvent>) {
        if self.bar.is_none() {
            let Ok(bar) = build_bar(window, self.with_toolbar, proxy) else { return };
            self.bar = Some(bar);
        }
        if !std::mem::replace(&mut self.open, true) {
            self.refresh(content);
        }
        if self.ready {
            self.show_bar();
        }
    }

    fn show_bar(&self) {
        if let Some(bar) = &self.bar {
            set_visible(bar, true);
            let _ = bar.focus();
            let _ = bar.evaluate_script("window.ShijuFindBar?.focus();");
        }
    }

    fn refresh(&mut self, content: &WebView) {
        self.revision = self.revision.wrapping_add(1);
        if let Ok(script) = page_find_query_script(&self.query, self.revision) {
            let _ = content.evaluate_script(&script);
        }
    }
}

#[cfg(not(windows))]
fn is_browser_window_active(window: &Window) -> bool {
    window.is_focused()
}

fn build_bar(
    window: &Window,
    with_toolbar: bool,
    proxy: &EventLoopProxy<UserEvent>,
) -> wry::Result<WebView> {
    let bar_proxy = proxy.clone();
    let builder = WebViewBuilder::new()
        .with_html(PAGE_FIND_BAR_HTML)
        .with_accept_first_mouse(true)
        .with_clipboard(true)
        .with_focused(false)
        .with_visible(false)
        .with_ipc_handler(move |request| {
            if let Some(event) = webview_ipc::parse_page_find_bar_message(request.body()) {
                let _ = bar_proxy.send_event(UserEvent::PageFind(event));
            }
        });

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use gtk::prelude::*;
        use tao::platform::unix::WindowExtUnix;
        use wry::{WebViewBuilderExtUnix, WebViewExtUnix};

        let container = window.default_vbox().ok_or(wry::Error::UnsupportedWindowHandle)?;
        let bar = builder.build_gtk(container)?;
        let widget = bar.webview();
        widget.set_size_request(-1, BAR_HEIGHT as i32);
        widget.set_no_show_all(true);
        container.set_child_packing(&widget, false, true, 0, gtk::PackType::Start);
        container.reorder_child(&widget, i32::from(with_toolbar));
        Ok(bar)
    }

    #[cfg(not(all(unix, not(target_os = "macos"))))]
    {
        let bar = builder.with_bounds(bar_bounds(window, with_toolbar)).build_as_child(window)?;
        #[cfg(windows)]
        webview_browser_views::install_find_shortcut(&bar, proxy);
        Ok(bar)
    }
}

fn set_visible(bar: &WebView, visible: bool) {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use gtk::prelude::*;
        use wry::WebViewExtUnix;
        bar.webview().set_visible(visible);
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    let _ = bar.set_visible(visible);
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn bar_bounds(window: &Window, with_toolbar: bool) -> wry::Rect {
    use webview_toolbar::{ViewRegion, window_regions};

    let size = window.inner_size().to_logical::<u32>(window.scale_factor());
    let (_, content) = window_regions(size.width, size.height, with_toolbar);
    let width = content.width.clamp(1, BAR_WIDTH);
    webview_browser_views::to_wry_rect(ViewRegion {
        x: content.width.saturating_sub(width),
        y: content.y,
        width,
        height: content.height.clamp(1, BAR_HEIGHT),
    })
}

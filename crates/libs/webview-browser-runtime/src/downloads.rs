//! The trusted downloads tab uses a separate WebView in the current browser window.

use config_ui::DesktopLocale;
use desktop_i18n::I18n;
use serde_json::{Value, json};
use tao::{event_loop::EventLoopProxy, window::Window};
use webview_browser_views::to_wry_rect;
use webview_core::events::{DownloadsEvent, UserEvent};
use webview_storage::downloads::{DownloadRecord, open_folder, read_history, remove_records};
use webview_toolbar::{ViewRegion, window_regions};
use wry::{WebView, WebViewBuilder};

#[cfg(all(unix, not(target_os = "macos")))]
use {
    gtk::prelude::*,
    tao::platform::unix::WindowExtUnix,
    wry::{WebViewBuilderExtUnix, WebViewExtUnix},
};

#[derive(Default)]
pub(crate) struct Page {
    view: Option<WebView>,
    active: bool,
    records: Vec<DownloadRecord>,
    last_snapshot: Value,
    clipboard: Option<arboard::Clipboard>,
}

impl Page {
    pub(crate) fn active(&self) -> bool {
        self.active
    }

    pub(crate) fn show(
        &mut self,
        window: &Window,
        content: &WebView,
        proxy: &EventLoopProxy<UserEvent>,
    ) -> wry::Result<()> {
        if self.view.is_none() {
            let size = window.inner_size().to_logical::<u32>(window.scale_factor());
            let (_, region) = window_regions(size.width, size.height, true);
            self.view = Some(build(window, region, proxy.clone())?);
        }
        let view = self.view.as_ref().expect("downloads view has been created");
        set_visible(content, false)?;
        if let Err(error) = set_visible(view, true) {
            let _ = set_visible(content, true);
            let _ = content.focus();
            return Err(error);
        }
        self.active = true;
        let _ = view.focus();
        self.request_refresh();
        Ok(())
    }

    pub(crate) fn hide(&mut self, content: &WebView) {
        if !self.active {
            return;
        }
        self.active = false;
        if let Some(view) = &self.view {
            let _ = set_visible(view, false);
        }
        let _ = set_visible(content, true);
        let _ = content.focus();
    }

    pub(crate) fn resize(&self, region: ViewRegion) {
        if let Some(view) = &self.view {
            let _ = view.set_bounds(to_wry_rect(region));
        }
    }

    pub(crate) fn visible_view(&self) -> Option<&WebView> {
        self.view.as_ref().filter(|_| self.active)
    }

    pub(crate) fn focus(&self) {
        if let Some(view) = self.visible_view() {
            let _ = view.focus();
        }
    }

    pub(crate) fn request_refresh(&self) {
        if let Some(view) = self.visible_view() {
            let _ = view.evaluate_script("window.downloadHistory?.refresh();");
        }
    }

    pub(crate) fn refresh(&mut self, locale: DesktopLocale) {
        let Some(view) = self.view.as_ref().filter(|_| self.active) else { return };
        let failed = match read_history() {
            Ok(records) => {
                self.records = records;
                false
            }
            Err(_) => true,
        };
        let i18n = I18n::new(locale);
        let language = match locale {
            DesktopLocale::SimplifiedChinese => "zh-CN",
            DesktopLocale::TraditionalChinese => "zh-TW",
            DesktopLocale::English => "en",
        };
        let rows = self
            .records
            .iter()
            .map(|record| {
                let available = record.available();
                let status = if !record.success {
                    "文件下载失败"
                } else if available {
                    "下载完成"
                } else {
                    "文件已移除"
                };
                json!({
                    "id": record.id,
                    "name": record.name.as_deref().unwrap_or(i18n.__("未知文件")),
                    "time": record.finished_at_ms,
                    "status": i18n.__(status),
                    "available": available,
                    "failed": !record.success,
                    "origin": record.origin,
                    "canCopy": record.link().is_some(),
                })
            })
            .collect::<Vec<_>>();
        let snapshot = json!({
            "labels": {
                "language": language,
                "title": i18n.__("下载记录"),
                "search": i18n.__("搜索下载记录"),
                "empty": i18n.__("暂无下载记录"),
                "noMatches": i18n.__("没有匹配的下载记录"),
                "folder": i18n.__("打开下载文件夹"),
                "back": i18n.__("返回网页"),
                "reveal": i18n.__(if cfg!(target_os = "macos") { "在 Finder 中显示" } else { "在文件夹中显示" }),
                "open": i18n.__("打开文件"),
                "copy": i18n.__("复制下载链接"),
                "noLink": i18n.__("没有可复制的下载链接"),
                "remove": i18n.__("从下载记录中移除"),
                "clear": i18n.__("清除全部"),
                "confirm": i18n.__("清除全部下载记录？"),
                "clearNote": i18n.__("已下载的文件会保留。"),
                "cancel": i18n.__("取消"),
                "today": i18n.__("今天"),
                "readError": i18n.__("无法读取下载记录"),
            },
            "rows": rows,
            "readError": failed,
        });
        if snapshot != self.last_snapshot {
            let script = format!("window.downloadHistory?.update({snapshot});");
            if view.evaluate_script(&script).is_ok() {
                self.last_snapshot = snapshot;
            }
        }
    }

    pub(crate) fn handle(&mut self, event: DownloadsEvent, locale: DesktopLocale) {
        if !self.active {
            return;
        }
        let i18n = I18n::new(locale);
        let (success, label) = match event {
            DownloadsEvent::Folder => (open_folder(), "无法打开下载文件夹"),
            DownloadsEvent::Open(id) => {
                (self.record(&id).is_some_and(DownloadRecord::open), "无法打开文件")
            }
            DownloadsEvent::Reveal(id) => {
                (self.record(&id).is_some_and(DownloadRecord::reveal), "无法在文件夹中显示文件")
            }
            DownloadsEvent::Copy(id) => {
                let Some(link) = self.record(&id).and_then(DownloadRecord::link).map(str::to_owned)
                else {
                    self.feedback(i18n, "没有可复制的下载链接");
                    return;
                };
                if self.clipboard.is_none() {
                    self.clipboard = arboard::Clipboard::new().ok();
                }
                if self.clipboard.as_mut().is_some_and(|clipboard| clipboard.set_text(link).is_ok())
                {
                    self.feedback(i18n, "已复制下载链接");
                } else {
                    self.feedback(i18n, "无法复制下载链接");
                }
                return;
            }
            DownloadsEvent::Remove(id) => {
                if self.record(&id).is_some() {
                    self.remove(&[id], locale);
                }
                return;
            }
            DownloadsEvent::Clear => {
                let ids = self.records.iter().map(|record| record.id.clone()).collect::<Vec<_>>();
                self.remove(&ids, locale);
                return;
            }
            _ => return,
        };
        if !success {
            self.feedback(i18n, label);
        }
    }

    fn record(&self, id: &str) -> Option<&DownloadRecord> {
        self.records.iter().find(|record| record.id == id)
    }

    fn remove(&mut self, ids: &[String], locale: DesktopLocale) {
        let result = remove_records(ids);
        self.refresh(locale);
        let label =
            if result.is_ok() { "已更新下载记录" } else { "无法移除下载记录" };
        self.feedback(I18n::new(locale), label);
    }

    fn feedback(&self, i18n: I18n, label: &'static str) {
        if let Some(view) = self.visible_view() {
            let label = json!(i18n.__(label));
            let _ = view.evaluate_script(&format!("window.downloadHistory?.feedback({label});"));
        }
    }
}

fn set_visible(view: &WebView, visible: bool) -> wry::Result<()> {
    #[cfg(all(unix, not(target_os = "macos")))]
    view.webview().set_no_show_all(!visible);
    view.set_visible(visible)
}

fn build(
    window: &Window,
    region: ViewRegion,
    proxy: EventLoopProxy<UserEvent>,
) -> wry::Result<WebView> {
    let builder = WebViewBuilder::new()
        .with_html(downloads_html())
        .with_visible(false)
        .with_focused(false)
        .with_bounds(to_wry_rect(region))
        .with_navigation_handler(|url| url == "about:blank")
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |request| {
            let body = request.body();
            if body.len() > 128 {
                return;
            }
            let event = match body.as_str() {
                "refresh" => DownloadsEvent::Refresh,
                "folder" => DownloadsEvent::Folder,
                "close" => DownloadsEvent::Close,
                "clear" => DownloadsEvent::Clear,
                _ => {
                    let Some((action, id)) = body.split_once(' ') else { return };
                    let id = id.to_owned();
                    match action {
                        "open" => DownloadsEvent::Open(id),
                        "copy" => DownloadsEvent::Copy(id),
                        "reveal" => DownloadsEvent::Reveal(id),
                        "remove" => DownloadsEvent::Remove(id),
                        _ => return,
                    }
                }
            };
            let _ = proxy.send_event(UserEvent::Downloads(event));
        });
    #[cfg(all(unix, not(target_os = "macos")))]
    return window
        .default_vbox()
        .ok_or(wry::Error::UnsupportedWindowHandle)
        .and_then(|container| builder.build_gtk(container));
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    builder.build_as_child(window)
}

fn downloads_html() -> String {
    macro_rules! icon {
        ($name:literal) => {
            include_str!(concat!("../../../../assets/icons/bootstrap/", $name, ".svg"))
        };
    }
    include_str!("downloads.html")
        .replace("{{arrow-left}}", icon!("arrow-left"))
        .replace("{{file-earmark}}", icon!("file-earmark"))
        .replace("{{folder2-open}}", icon!("folder2-open"))
        .replace("{{link-45deg}}", icon!("link-45deg"))
        .replace("{{search}}", icon!("search"))
        .replace("{{x-lg}}", icon!("x-lg"))
}

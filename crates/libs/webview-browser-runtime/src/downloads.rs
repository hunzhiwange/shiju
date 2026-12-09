//! Trusted downloads window. The page sees display metadata and opaque record IDs only.

use std::path::Path;
use std::process::{Command, Stdio};

use config_ui::DesktopLocale;
use desktop_i18n::I18n;
use serde_json::{Value, json};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use webview_downloads::{DownloadRecord, download_directory, read_history};
use wry::WebViewBuilder;

enum Action {
    Refresh,
    Folder,
    Reveal(String),
}

pub(crate) fn open_window(locale: DesktopLocale) -> std::io::Result<()> {
    let locale = match locale {
        DesktopLocale::SimplifiedChinese => "--locale=zh-CN",
        DesktopLocale::TraditionalChinese => "--locale=zh-TW",
        DesktopLocale::English => "--locale=en",
    };
    let mut child = Command::new(std::env::current_exe()?)
        .args(["--downloads", locale])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub(crate) fn run(locale: DesktopLocale) {
    let i18n = I18n::new(locale);
    let title = i18n.__("下载记录");
    let error = i18n.__("无法打开下载记录");
    let event_loop = EventLoopBuilder::<Action>::with_user_event().build();
    let Ok(window) = WindowBuilder::new()
        .with_title(title)
        .with_visible(false)
        .with_inner_size(tao::dpi::LogicalSize::new(660.0, 510.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(340.0, 280.0))
        .build(&event_loop)
    else {
        webview_external_protocol::dialog::show_error_dialog(title, error);
        return;
    };
    let proxy = event_loop.create_proxy();
    let builder = WebViewBuilder::new()
        .with_html(include_str!("downloads.html"))
        .with_navigation_handler(|url| url == "about:blank")
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |request| {
            let body = request.body();
            if body.len() > 128 {
                return;
            }
            let action = match body.as_str() {
                "refresh" => Action::Refresh,
                "folder" => Action::Folder,
                _ => {
                    let Some(id) = body.strip_prefix("reveal ") else { return };
                    Action::Reveal(id.to_owned())
                }
            };
            let _ = proxy.send_event(action);
        });
    #[cfg(all(unix, not(target_os = "macos")))]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;

        window
            .default_vbox()
            .ok_or(wry::Error::UnsupportedWindowHandle)
            .and_then(|container| builder.build_gtk(container))
    };
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    let webview = builder.build(&window);
    let Ok(webview) = webview else {
        webview_external_protocol::dialog::show_error_dialog(title, error);
        return;
    };
    let language = match locale {
        DesktopLocale::SimplifiedChinese => "zh-CN",
        DesktopLocale::TraditionalChinese => "zh-TW",
        DesktopLocale::English => "en",
    };
    let labels = json!({
        "language": language,
        "title": title,
        "search": i18n.__("搜索下载记录"),
        "empty": i18n.__("暂无下载记录"),
        "noMatches": i18n.__("没有匹配的下载记录"),
        "folder": i18n.__("打开下载文件夹"),
        "reveal": i18n.__("在文件夹中显示"),
        "readError": i18n.__("无法读取下载记录"),
    });
    let mut records = Vec::<DownloadRecord>::new();
    let mut last_view = Value::Null;
    crate::window_events::set_window_visible(&window, &webview, true);
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                *flow = ControlFlow::Exit
            }
            Event::UserEvent(Action::Refresh) => {
                let read_error = match read_history() {
                    Ok(history) => {
                        records = history;
                        false
                    }
                    Err(_) => true,
                };
                let rows = records
                    .iter()
                    .map(|record| {
                        let available = record.path.as_deref().is_some_and(Path::is_file);
                        let status = i18n.__(if !record.success {
                            "文件下载失败"
                        } else if available {
                            "下载完成"
                        } else {
                            "文件已移除"
                        });
                        json!({
                            "id": record.id,
                            "name": record.name.as_deref().unwrap_or(i18n.__("未知文件")),
                            "time": record.finished_at_ms,
                            "status": status,
                            "available": available,
                            "failed": !record.success,
                        })
                    })
                    .collect::<Vec<_>>();
                let snapshot = json!({"labels": labels, "rows": rows, "readError": read_error});
                if snapshot != last_view {
                    let script = format!("window.downloadHistory?.update({snapshot});");
                    if webview.evaluate_script(&script).is_ok() {
                        last_view = snapshot;
                    }
                }
            }
            Event::UserEvent(Action::Folder) => {
                if !download_directory()
                    .is_some_and(|path| path.is_dir() && open::that(path).is_ok())
                {
                    webview_external_protocol::dialog::show_error_dialog(
                        title,
                        i18n.__("无法打开下载文件夹"),
                    );
                }
            }
            Event::UserEvent(Action::Reveal(id)) => {
                let path = records
                    .iter()
                    .find(|record| record.id == id && record.success)
                    .and_then(|record| record.path.as_deref());
                if !path.is_some_and(|path| path.is_absolute() && path.is_file() && reveal(path)) {
                    webview_external_protocol::dialog::show_error_dialog(
                        title,
                        i18n.__("无法在文件夹中显示文件"),
                    );
                }
            }
            _ => {}
        }
    });
}

fn reveal(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    return Command::new("/usr/bin/open")
        .arg("-R")
        .arg(path)
        .status()
        .is_ok_and(|status| status.success());
    #[cfg(windows)]
    return Command::new("explorer.exe").arg("/select,").arg(path).spawn().is_ok();
    #[cfg(all(unix, not(target_os = "macos")))]
    path.parent().is_some_and(|folder| open::that(folder).is_ok())
}

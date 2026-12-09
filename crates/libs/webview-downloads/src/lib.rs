//! Native browser downloads and history shared by all browser helper processes.

#![cfg(not(any(target_arch = "wasm32", coverage)))]

#[cfg(all(unix, not(target_os = "macos")))]
mod gtk;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(all(unix, not(target_os = "macos")))]
pub use gtk::install as install_gtk;
#[cfg(target_os = "macos")]
pub use macos::{AttachmentNavigationDelegate, enable_attachments};
#[cfg(unix)]
use webview_storage::downloads::download_directory;

use std::path::{Path, PathBuf};
use std::rc::Rc;
#[cfg(unix)]
use std::{cell::RefCell, collections::HashSet};

#[derive(Clone)]
pub struct Downloads {
    log_path: PathBuf,
    report: Rc<dyn Fn(bool)>,
    #[cfg(unix)]
    reserved: Rc<RefCell<HashSet<PathBuf>>>,
}

impl Downloads {
    pub fn new(log_path: PathBuf, report: impl Fn(bool) + 'static) -> Self {
        Self {
            log_path,
            report: Rc::new(report),
            #[cfg(unix)]
            reserved: Rc::default(),
        }
    }

    fn finish(&self, path: Option<&Path>, succeeded: bool, source: Option<&str>) {
        let success = succeeded && path.is_some_and(Path::is_file);
        if !success {
            webview_storage::append_log(&self.log_path, "WebView download failed.");
        }
        if webview_storage::downloads::record(path, success, source).is_err() {
            webview_storage::append_log(&self.log_path, "Could not save WebView download history.");
        }
        (self.report)(success);
    }

    #[cfg(unix)]
    fn reserve_destination(&self, suggested_name: &str) -> Option<Destination> {
        let dir = download_directory()?;
        std::fs::create_dir_all(&dir).ok()?;
        let name: String = suggested_name
            .chars()
            .map(|c| if c.is_control() || c == '/' || c == '\\' { '_' } else { c })
            .collect();
        let name = name.trim();
        let name = if matches!(name, "" | "." | "..") { "download" } else { name };
        let (stem, extension) = name.split_once('.').unwrap_or((name, ""));
        let mut reserved = self.reserved.borrow_mut();
        for index in 0..10_000 {
            let filename = match (index, extension) {
                (0, _) => name.to_owned(),
                (_, "") => format!("{stem} ({index})"),
                _ => format!("{stem} ({index}).{extension}"),
            };
            let path = dir.join(filename);
            let available = match path.symlink_metadata() {
                Ok(_) => false,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
                Err(_) => return None,
            };
            if available && reserved.insert(path.clone()) {
                return Some(Destination { path, reserved: self.reserved.clone() });
            }
        }
        None
    }
}

#[cfg(unix)]
struct Destination {
    path: PathBuf,
    reserved: Rc<RefCell<HashSet<PathBuf>>>,
}

#[cfg(unix)]
impl Drop for Destination {
    fn drop(&mut self) {
        self.reserved.borrow_mut().remove(&self.path);
    }
}

#[cfg(target_os = "macos")]
pub fn with_downloads(builder: wry::WebViewBuilder<'_>) -> wry::WebViewBuilder<'_> {
    // Keep Wry's download navigation policy. The installed WKDownload delegate owns the transfer.
    builder.with_download_started_handler(|_, _| true)
}

#[cfg(windows)]
pub fn with_downloads<'a>(
    builder: wry::WebViewBuilder<'a>,
    downloads: &Downloads,
) -> wry::WebViewBuilder<'a> {
    let downloads = downloads.clone();
    // WebView2 keeps its native Downloads UI when no custom start handler is installed.
    builder.with_download_completed_handler(move |uri, path, success| {
        downloads.finish(path.as_deref(), success, Some(&uri));
    })
}

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use webkit2gtk::{DownloadExt, URIRequestExt, WebContextExt, WebViewExt};
use wry::WebViewExtUnix;

use crate::Downloads;

pub fn install(webview: &wry::WebView, downloads: Downloads) {
    let Some(context) = webview.webview().context() else { return };
    // Related popup views use the same context and this same download handler.
    context.connect_download_started(move |_, download| {
        let destination = Rc::new(RefCell::new(None));
        let succeeded = Rc::new(Cell::new(true));
        download.connect_decide_destination({
            let downloads = downloads.clone();
            let destination = destination.clone();
            move |download, name| {
                if let Some(target) = downloads.reserve_destination(name)
                    && let Ok(url) = url::Url::from_file_path(&target.path)
                {
                    download.set_allow_overwrite(false);
                    download.set_destination(url.as_str());
                    destination.replace(Some(target));
                } else {
                    download.cancel();
                }
                true
            }
        });
        download.connect_failed({
            let succeeded = succeeded.clone();
            move |_, _| succeeded.set(false)
        });
        let downloads = downloads.clone();
        download.connect_finished(move |download| {
            let destination = destination.take();
            let uri = download.request().and_then(|request| request.uri());
            downloads.finish(
                destination.as_ref().map(|target| target.path.as_path()),
                succeeded.get(),
                uri.as_ref().map(|uri| uri.as_str()),
            );
        });
    });
}

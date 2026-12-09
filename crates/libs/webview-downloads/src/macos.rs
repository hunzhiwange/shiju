use std::{cell::RefCell, collections::HashMap, ptr::null_mut};

use block2::Block;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{DeclaredClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSData, NSError, NSHTTPURLResponse, NSString, NSURL, NSURLResponse};
use objc2_web_kit::{
    WKDownload, WKDownloadDelegate, WKNavigationAction, WKNavigationDelegate, WKNavigationResponse,
    WKNavigationResponsePolicy, WKWebView,
};

use crate::{Destination, Downloads};

struct DownloadTransfers {
    history: Downloads,
    destinations: RefCell<HashMap<*const WKDownload, Destination>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = DownloadTransfers]
    struct DownloadDelegate;

    unsafe impl NSObjectProtocol for DownloadDelegate {}

    unsafe impl WKDownloadDelegate for DownloadDelegate {
        #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
        fn decide_destination(
            &self,
            download: &WKDownload,
            _response: &NSURLResponse,
            suggested_filename: &NSString,
            completion: &Block<dyn Fn(*mut NSURL)>,
        ) {
            let Some(destination) =
                self.ivars().history.reserve_destination(&suggested_filename.to_string())
            else {
                self.finish(download, false);
                unsafe { download.setDelegate(None) };
                completion.call((null_mut(),));
                return;
            };
            let path = NSString::from_str(&destination.path.to_string_lossy());
            let url = NSURL::fileURLWithPath_isDirectory(&path, false);
            self.ivars().destinations.borrow_mut().insert(download, destination);
            completion.call((Retained::as_ptr(&url).cast_mut(),));
        }

        #[unsafe(method(downloadDidFinish:))]
        fn did_finish(&self, download: &WKDownload) {
            self.finish(download, true);
        }

        #[unsafe(method(download:didFailWithError:resumeData:))]
        fn did_fail(&self, download: &WKDownload, _error: &NSError, _resume_data: Option<&NSData>) {
            self.finish(download, false);
        }
    }
);

impl DownloadDelegate {
    fn finish(&self, download: &WKDownload, success: bool) {
        let destination =
            self.ivars().destinations.borrow_mut().remove(&(download as *const WKDownload));
        let source = download_source(download);
        self.ivars().history.finish(
            destination.as_ref().map(|target| target.path.as_path()),
            success,
            source.as_deref(),
        );
    }
}

fn download_source(download: &WKDownload) -> Option<String> {
    let request = unsafe { download.originalRequest() }?;
    Some(request.URL()?.absoluteString()?.to_string())
}

pub struct NavigationDelegates {
    original: Retained<ProtocolObject<dyn WKNavigationDelegate>>,
    download: Retained<DownloadDelegate>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = NavigationDelegates]
    pub struct AttachmentNavigationDelegate;

    unsafe impl NSObjectProtocol for AttachmentNavigationDelegate {
        #[unsafe(method(respondsToSelector:))]
        fn responds_to_selector(&self, selector: Sel) -> bool {
            let responds: bool = unsafe { msg_send![super(self), respondsToSelector: selector] };
            responds || self.ivars().original.respondsToSelector(selector)
        }
    }

    impl AttachmentNavigationDelegate {
        #[unsafe(method_id(forwardingTargetForSelector:))]
        fn forwarding_target(&self, _selector: Sel) -> Retained<AnyObject> {
            Retained::from(&*self.ivars().original)
        }
    }

    unsafe impl WKNavigationDelegate for AttachmentNavigationDelegate {
        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn action_became_download(&self, _webview: &WKWebView, _action: &WKNavigationAction, download: &WKDownload) {
            unsafe { download.setDelegate(Some(ProtocolObject::from_ref(&*self.ivars().download))) };
        }

        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn response_became_download(&self, _webview: &WKWebView, _response: &WKNavigationResponse, download: &WKDownload) {
            unsafe { download.setDelegate(Some(ProtocolObject::from_ref(&*self.ivars().download))) };
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_response(
            &self,
            webview: &WKWebView,
            response: &WKNavigationResponse,
            decision: &Block<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            // Wry's default policy only checks the MIME type. PDFs and images can still
            // be explicit attachments.
            let attachment = unsafe { response.response() }
                .downcast::<NSHTTPURLResponse>()
                .ok()
                .and_then(|response| response.valueForHTTPHeaderField(&NSString::from_str("Content-Disposition")))
                .is_some_and(|value| is_attachment(&value.to_string()));
            if attachment {
                decision.call((WKNavigationResponsePolicy::Download,));
            } else {
                unsafe {
                    self.ivars().original.webView_decidePolicyForNavigationResponse_decisionHandler(
                        webview, response, decision,
                    );
                }
            }
        }
    }
);

pub fn enable_attachments(
    webview: &wry::WebView,
    history: Downloads,
) -> Option<Retained<AttachmentNavigationDelegate>> {
    use wry::WebViewExtMacOS;

    let mtm = MainThreadMarker::new()?;
    let webview = webview.webview();
    // WKDownload and its navigation policies were added in macOS 11.3.
    objc2::runtime::AnyClass::get(c"WKDownload")?;
    let original = unsafe { webview.navigationDelegate() }?;
    if !original
        .respondsToSelector(sel!(webView:decidePolicyForNavigationResponse:decisionHandler:))
    {
        return None;
    }
    let download = mtm
        .alloc::<DownloadDelegate>()
        .set_ivars(DownloadTransfers { history, destinations: RefCell::default() });
    let download: Retained<DownloadDelegate> = unsafe { msg_send![super(download), init] };
    let delegate = mtm
        .alloc::<AttachmentNavigationDelegate>()
        .set_ivars(NavigationDelegates { original, download });
    let delegate: Retained<AttachmentNavigationDelegate> =
        unsafe { msg_send![super(delegate), init] };
    unsafe { webview.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
    // WKWebView's delegate reference is weak. The caller keeps this guard alive.
    Some(delegate)
}

fn is_attachment(value: &str) -> bool {
    let disposition = value.split(';').next().unwrap_or_default();
    disposition.trim().eq_ignore_ascii_case("attachment")
}

#[cfg(test)]
#[path = "macos_downloads_tests.rs"]
mod tests;

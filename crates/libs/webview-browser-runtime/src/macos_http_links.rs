//! Send clicked cleartext links to the system browser when ATS blocks them in the app WebView.

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, NSObjectProtocol, ProtocolObject};
use objc2::{DeclaredClass, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSObject, NSString};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandler, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime,
};
use tao::event_loop::EventLoopProxy;
use webview_core::{events::UserEvent, navigation::is_safe_navigation_url};
use wry::WebViewExtMacOS;

const HTTP_LINK_SCRIPT: &str = r#"
    window.addEventListener('click', event => {
        if (!event.isTrusted || event.defaultPrevented || event.button !== 0) return;

        const link = event.composedPath().find(node =>
            node instanceof HTMLAnchorElement || node instanceof HTMLAreaElement
        );
        if (!link?.hasAttribute('href') || link.hasAttribute('download') ||
            link.protocol !== 'http:' || !link.host || link.username || link.password) return;

        event.preventDefault();
        window.webkit.messageHandlers.shijuOpenHttpLink.postMessage(link.href);
    });
"#;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = EventLoopProxy<UserEvent>]
    struct ShijuHttpLinkHandler;

    unsafe impl NSObjectProtocol for ShijuHttpLinkHandler {}

    unsafe impl WKScriptMessageHandler for ShijuHttpLinkHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn open_link(&self, _controller: &WKUserContentController, message: &WKScriptMessage) {
            if !unsafe { message.frameInfo().isMainFrame() } {
                return;
            }
            let body = unsafe { message.body() };
            if let Ok(url) = body.downcast::<NSString>() {
                let url = url.to_string();
                if url.starts_with("http://") && is_safe_navigation_url(&url) {
                    let _ = self.ivars().send_event(UserEvent::OpenExternal(url));
                }
            }
        }
    }
);

pub(crate) fn install(webview: &wry::WebView, proxy: EventLoopProxy<UserEvent>) {
    if AnyClass::get(c"WKContentWorld").is_none() {
        return;
    }
    let controller = webview.manager();
    let mtm = controller.mtm();
    let handler = mtm.alloc::<ShijuHttpLinkHandler>().set_ivars(proxy);
    let handler: Retained<ShijuHttpLinkHandler> = unsafe { msg_send![super(handler), init] };

    // Keep the message handler out of the page's JavaScript world. Only the
    // main-frame script can request a browser launch after a real click.
    unsafe {
        let world = WKContentWorld::defaultClientWorld(mtm);
        controller.addScriptMessageHandler_contentWorld_name(
            ProtocolObject::from_ref(&*handler),
            &world,
            &NSString::from_str("shijuOpenHttpLink"),
        );
        let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            mtm.alloc(),
            &NSString::from_str(HTTP_LINK_SCRIPT),
            WKUserScriptInjectionTime::AtDocumentStart,
            true,
            &world,
        );
        controller.addUserScript(&script);
    }
}

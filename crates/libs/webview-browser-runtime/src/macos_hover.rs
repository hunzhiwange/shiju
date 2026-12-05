use std::cell::Cell;

use objc2::rc::{Retained, Weak};
use objc2::runtime::NSObjectProtocol;
use objc2::{DeclaredClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSEvent, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow};
use objc2_foundation::{NSObject, NSRect};
use tao::{event_loop::EventLoopProxy, window::Window};
use webview_core::events::UserEvent;
use wry::{WebView, WebViewExtMacOS};

use crate::macos_visibility::EmbeddedVisibility;

struct HoverState {
    view: Weak<NSView>,
    inside: Cell<bool>,
    proxy: EventLoopProxy<UserEvent>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = HoverState]
    struct ShijuContentHoverObserver;

    unsafe impl NSObjectProtocol for ShijuContentHoverObserver {}

    impl ShijuContentHoverObserver {
        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.update_hover();
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, _event: &NSEvent) {
            // The find bar can cover part of the tracking area.
            self.update_hover();
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.ivars().inside.set(false);
        }
    }
);

impl ShijuContentHoverObserver {
    fn update_hover(&self) {
        let state = self.ivars();
        let inside = state.view.load().is_some_and(|view| hovered_window(&view).is_some());
        if !state.inside.replace(inside) && inside {
            let _ = state.proxy.send_event(UserEvent::ContentPointerEntered);
        }
    }
}

pub(crate) struct ContentHover {
    view: Retained<NSView>,
    area: Retained<NSTrackingArea>,
    _observer: Retained<ShijuContentHoverObserver>,
}

impl ContentHover {
    pub(crate) fn install(webview: &WebView, proxy: EventLoopProxy<UserEvent>) -> Self {
        let view = webview.webview().into_super().into_super();
        let mtm = view.mtm();
        let observer = mtm.alloc::<ShijuContentHoverObserver>().set_ivars(HoverState {
            view: Weak::new(&view),
            inside: Cell::new(false),
            proxy,
        });
        let observer: Retained<ShijuContentHoverObserver> =
            unsafe { msg_send![super(observer), init] };
        let options = NSTrackingAreaOptions::ActiveAlways
            | NSTrackingAreaOptions::InVisibleRect
            | NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::MouseMoved;
        // The observer outlives the tracking area and implements its mouse callbacks.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                mtm.alloc(),
                NSRect::ZERO,
                options,
                Some(&observer),
                None,
            )
        };
        view.addTrackingArea(&area);
        Self { view, area, _observer: observer }
    }
}

impl Drop for ContentHover {
    fn drop(&mut self) {
        self.view.removeTrackingArea(&self.area);
    }
}

fn hovered_window(view: &NSView) -> Option<Retained<NSWindow>> {
    let window = view.window()?;
    if !window.isVisible()
        || window.attachedSheet().is_some()
        || NSEvent::pressedMouseButtons() != 0
    {
        return None;
    }
    let root = window.contentView()?;
    let point = window.mouseLocationOutsideOfEventStream();
    // SAFETY: The retained window keeps its content view hierarchy alive on the main thread.
    let parent = unsafe { root.superview() };
    let point = parent.map_or(point, |parent| parent.convertPoint_fromView(point, None));
    if !root.hitTest(point)?.isDescendantOf(view)
        || NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(
            NSEvent::mouseLocation(),
            0,
            view.mtm(),
        ) != window.windowNumber()
    {
        return None;
    }
    Some(window)
}

pub(crate) fn focus_hovered(
    window: &Window,
    webview: &WebView,
    embedded: Option<&mut EmbeddedVisibility>,
) {
    let view = webview.webview();
    let Some(native) = hovered_window(&view) else { return };
    if native.isKeyWindow()
        && native
            .firstResponder()
            .and_then(|responder| responder.downcast::<NSView>().ok())
            .is_some_and(|responder| responder.isDescendantOf(&view))
    {
        return;
    }
    if let Some(embedded) = embedded {
        embedded.focus_hovered(&native, webview);
        return;
    }
    if !native.isKeyWindow() {
        window.set_focus();
    }
    let _ = webview.focus();
}

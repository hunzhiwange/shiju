use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_app_kit::{NSWindow, NSWorkspace, NSWorkspaceDidActivateApplicationNotification};
use objc2_foundation::{NSNotificationCenter, NSOperationQueue};
use tao::event_loop::EventLoopProxy;
use tao::platform::macos::WindowExtMacOS;
use tao::window::Window;
use webview_core::events::UserEvent;

pub(crate) struct EmbeddedVisibility {
    desktop_pid: libc::pid_t,
    requested: bool,
    helper_active: bool,
    focus_on_activation: bool,
    workspace: Retained<NSWorkspace>,
    notifications: Retained<NSNotificationCenter>,
    observer: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl EmbeddedVisibility {
    pub(crate) fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        let desktop_pid = unsafe { libc::getppid() };
        let workspace = NSWorkspace::sharedWorkspace();
        let notifications = workspace.notificationCenter();
        let callback = RcBlock::new(move |_| {
            let _ = proxy.send_event(UserEvent::FrontmostApplicationChanged);
        });
        let observer = unsafe {
            notifications.addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceDidActivateApplicationNotification),
                None,
                Some(&NSOperationQueue::mainQueue()),
                &callback,
            )
        };
        Self {
            desktop_pid,
            requested: false,
            helper_active: false,
            focus_on_activation: false,
            workspace,
            notifications,
            observer,
        }
    }

    pub(crate) fn set_requested(&mut self, window: &Window, webview: &wry::WebView, visible: bool) {
        self.requested = visible;
        self.sync(window, webview);
    }

    pub(crate) fn focus_hovered(&mut self, window: &NSWindow, webview: &wry::WebView) {
        if !self.requested {
            return;
        }
        let frontmost = self.workspace.frontmostApplication().map(|app| app.processIdentifier());
        if frontmost == Some(self.desktop_pid) {
            let _ = webview.focus();
            self.focus_on_activation = true;
            crate::control_pipe::emit_app_focus_request();
        } else if frontmost == Some(std::process::id() as libc::pid_t) {
            if !window.isKeyWindow() {
                window.makeKeyWindow();
            }
            let _ = webview.focus();
        }
    }

    pub(crate) fn sync(&mut self, window: &Window, webview: &wry::WebView) {
        let frontmost = self.workspace.frontmostApplication().map(|app| app.processIdentifier());
        let helper_active = frontmost == Some(std::process::id() as libc::pid_t);
        let desktop_active = frontmost == Some(self.desktop_pid);
        let visible = self.requested && (helper_active || desktop_active);

        let native = unsafe { &*window.ns_window().cast::<NSWindow>() };
        match (native.isVisible(), visible) {
            (false, true) => {
                native.orderFrontRegardless();
                let _ = webview.focus();
                self.focus_on_activation = true;
                if desktop_active {
                    crate::control_pipe::emit_app_focus_request();
                }
            }
            (true, false) => native.orderOut(None),
            _ => {}
        }

        if !visible {
            self.focus_on_activation = false;
        } else if helper_active
            && std::mem::take(&mut self.focus_on_activation)
            && !native.isKeyWindow()
        {
            native.makeKeyWindow();
        }

        if self.helper_active != helper_active {
            self.helper_active = helper_active;
            crate::control_pipe::emit_focus(helper_active);
        }
    }
}

impl Drop for EmbeddedVisibility {
    fn drop(&mut self) {
        unsafe { self.notifications.removeObserver(self.observer.as_ref()) };
    }
}

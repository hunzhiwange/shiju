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
        // AppKit delivers on the main queue; the block only sends a thread-safe event.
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
            workspace,
            notifications,
            observer,
        }
    }

    pub(crate) fn set_requested(&mut self, window: &Window, visible: bool) {
        self.requested = visible;
        self.sync(window);
    }

    pub(crate) fn sync(&mut self, window: &Window) {
        let frontmost = self.workspace.frontmostApplication().map(|app| app.processIdentifier());
        let helper_active = frontmost == Some(std::process::id() as libc::pid_t);
        let visible = self.requested && (helper_active || frontmost == Some(self.desktop_pid));

        // Tao owns this NSWindow and this code runs on its main thread.
        let native = unsafe { &*window.ns_window().cast::<NSWindow>() };
        match (native.isVisible(), visible) {
            (false, true) => native.orderFrontRegardless(),
            (true, false) => native.orderOut(None),
            _ => {}
        }

        if self.helper_active != helper_active {
            self.helper_active = helper_active;
            crate::control_pipe::emit_focus(helper_active);
        }
    }
}

impl Drop for EmbeddedVisibility {
    fn drop(&mut self) {
        // The token belongs to this notification center.
        unsafe { self.notifications.removeObserver(self.observer.as_ref()) };
    }
}

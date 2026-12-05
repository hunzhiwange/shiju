use gtk::{gdk, glib::Propagation, prelude::*};
use wry::{WebView, WebViewExtUnix};

pub(crate) fn install(webview: &WebView) {
    let widget = webview.webview();
    widget.add_events(gdk::EventMask::ENTER_NOTIFY_MASK);
    widget.connect_enter_notify_event(|widget, event| {
        let mouse_buttons = gdk::ModifierType::BUTTON1_MASK
            | gdk::ModifierType::BUTTON2_MASK
            | gdk::ModifierType::BUTTON3_MASK;
        if event.mode() == gdk::CrossingMode::Normal
            && event.detail() != gdk::NotifyType::Inferior
            && !event.state().intersects(mouse_buttons)
            && widget.is_mapped()
            && gtk::grab_get_current().is_none()
            && let Some(window) = widget.toplevel().and_downcast::<gtk::Window>()
        {
            if !window.is_active() {
                window.present_with_time(event.time());
            }
            if !widget.is_focus() {
                widget.grab_focus();
            }
        }
        Propagation::Proceed
    });
}

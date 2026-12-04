use tao::{event_loop::EventLoopProxy, platform::windows::WindowExtWindows, window::Window};
use webview_core::events::{PageFindEvent, UserEvent};
use webview2_com::{
    AcceleratorKeyPressedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        COREWEBVIEW2_PHYSICAL_KEY_STATUS,
    },
};
use windows::Win32::UI::{
    Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_F, VK_MENU, VK_SHIFT},
    WindowsAndMessaging::GetForegroundWindow,
};
use wry::{WebView, WebViewExtWindows};

pub fn install_find_shortcut(view: &WebView, proxy: &EventLoopProxy<UserEvent>) {
    let proxy = proxy.clone();
    // WebView2 handles browser accelerators before dispatching the DOM key event.
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
            let mut key = 0;
            // These values and the keyboard state are read on the controller's UI thread.
            unsafe {
                args.KeyEventKind(&mut kind)?;
                args.VirtualKey(&mut key)?;
                if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    && key == u32::from(VK_F.0)
                    && GetKeyState(i32::from(VK_CONTROL.0)) < 0
                    && GetKeyState(i32::from(VK_SHIFT.0)) >= 0
                    && GetKeyState(i32::from(VK_MENU.0)) >= 0
                {
                    args.SetHandled(true)?;
                    let mut physical = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                    args.PhysicalKeyStatus(&mut physical)?;
                    if !physical.WasKeyDown.as_bool() {
                        let _ = proxy.send_event(UserEvent::PageFind(PageFindEvent::Open));
                    }
                }
            }
        }
        Ok(())
    }));
    // DOM handling still works if the controller declines the accelerator hook.
    let _ = unsafe { view.controller().add_AcceleratorKeyPressed(&handler, &mut 0) };
}

pub fn is_browser_window_active(window: &Window) -> bool {
    // Tao tracks focus on the top-level HWND. WebView2 receives it on a child HWND.
    let foreground = unsafe { GetForegroundWindow() };
    foreground.0 as isize == window.hwnd()
}

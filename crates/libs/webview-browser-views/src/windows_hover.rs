use std::time::{Duration, Instant};

use tao::{platform::windows::WindowExtWindows, window::Window};
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, GetFocus, IsWindowEnabled, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
        },
        WindowsAndMessaging::{GetCursorPos, IsChild, SetForegroundWindow, WindowFromPoint},
    },
};
use wry::{WebView, WebViewExtWindows};

use crate::is_browser_window_active;

const HOVER_CHECK_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Default)]
pub struct ContentHover {
    next_check: Option<Instant>,
    inside: bool,
}

impl ContentHover {
    pub fn update(&mut self, window: &Window, webview: &WebView) -> Option<Instant> {
        let hwnd = HWND(window.hwnd() as _);
        if !window.is_visible()
            || window.is_minimized()
            || !unsafe { IsWindowEnabled(hwnd).as_bool() }
        {
            *self = Self::default();
            return None;
        }

        let now = Instant::now();
        if let Some(next_check) = self.next_check
            && now < next_check
        {
            return Some(next_check);
        }

        // WebView2 receives mouse messages in child windows that Tao does not own.
        let mut cursor = POINT::default();
        let host = webview.hwnd();
        let inside = unsafe {
            GetCursorPos(&mut cursor).is_ok()
                && contains_window(host, WindowFromPoint(cursor))
                && [VK_LBUTTON, VK_MBUTTON, VK_RBUTTON]
                    .into_iter()
                    .all(|button| GetAsyncKeyState(i32::from(button.0)) >= 0)
        };
        if !std::mem::replace(&mut self.inside, inside) && inside {
            focus_content(window, webview, hwnd, host);
        }
        let next_check = now + HOVER_CHECK_INTERVAL;
        self.next_check = Some(next_check);
        Some(next_check)
    }
}

fn contains_window(parent: HWND, child: HWND) -> bool {
    parent == child || unsafe { IsChild(parent, child).as_bool() }
}

fn focus_content(window: &Window, webview: &WebView, hwnd: HWND, host: HWND) {
    if is_browser_window_active(window) {
        if contains_window(host, unsafe { GetFocus() }) {
            return;
        }
    } else if !unsafe { SetForegroundWindow(hwnd).as_bool() } {
        return;
    }
    let _ = webview.focus();
}

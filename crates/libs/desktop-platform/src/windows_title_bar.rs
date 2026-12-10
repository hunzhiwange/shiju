//! Integrates the Win32 caption buttons into the client area of the main window.

use iced::window::{Window, raw_window_handle::RawWindowHandle};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{
        Dwm::{
            DWMWA_CAPTION_BUTTON_BOUNDS, DWMWA_EXTENDED_FRAME_BOUNDS, DwmDefWindowProc,
            DwmExtendFrameIntoClientArea, DwmGetWindowAttribute,
        },
        Gdi::ClientToScreen,
    },
    UI::{
        Controls::MARGINS,
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        Shell::{DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GWL_STYLE, GetClientRect, GetWindowLongW, GetWindowRect, HTCAPTION, HTCLIENT, HTCLOSE,
            HTMAXBUTTON, HTMINBUTTON, HTSYSMENU, HTTOP, HTTOPLEFT, HTTOPRIGHT, IsIconic,
            IsWindowVisible, IsZoomed, SM_CXPADDEDBORDER, SM_CYSIZEFRAME, SWP_FRAMECHANGED,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WM_ACTIVATE,
            WM_DPICHANGED, WM_DWMCOMPOSITIONCHANGED, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCDESTROY,
            WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE,
            WM_STYLECHANGED, WS_CAPTION, WS_THICKFRAME,
        },
    },
};

const SUBCLASS_ID: usize = 1;
const BASE_DPI: f32 = 96.0;
const DEFAULT_BUTTON_HEIGHT: f32 = 32.0;
const DEFAULT_BUTTON_WIDTH: f32 = 150.0;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub right: f32,
    pub button_height: f32,
}

/// Call from `iced::window::run` on the thread that owns the window.
pub fn install(window: &dyn Window) -> Result<(), &'static str> {
    let hwnd = hwnd(window).ok_or("主窗口没有可用的 Win32 句柄")?;
    // SAFETY: The Iced window callback runs on the owning UI thread. The subclass has no userdata.
    unsafe {
        let mut data = 0;
        if GetWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID, &mut data) != 0 {
            return Ok(());
        }
        if !extend_frame(hwnd) {
            return Err("无法延伸 Windows 主窗口框架");
        }
        if SetWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID, 0) == 0 {
            DwmExtendFrameIntoClientArea(hwnd, &MARGINS::default());
            return Err("无法安装 Windows 主窗口标题栏处理器");
        }
        if update_frame(hwnd) == 0 {
            RemoveWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID);
            DwmExtendFrameIntoClientArea(hwnd, &MARGINS::default());
            update_frame(hwnd);
            return Err("无法应用 Windows 主窗口标题栏");
        }
    }
    Ok(())
}

/// Return Iced logical units. Minimized windows have undefined DWM caption bounds.
pub fn insets(window: &dyn Window) -> Option<Insets> {
    let hwnd = hwnd(window)?;
    // SAFETY: Iced owns the handle for the duration of this UI-thread callback.
    unsafe {
        let mut data = 0;
        if GetWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID, &mut data) == 0
            || !has_caption(hwnd)
        {
            return Some(Insets::default());
        }
        if IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 {
            return None;
        }

        let mut client = RECT::default();
        let mut origin = POINT::default();
        let mut outer = RECT::default();
        if GetClientRect(hwnd, &mut client) == 0
            || ClientToScreen(hwnd, &mut origin) == 0
            || GetWindowRect(hwnd, &mut outer) == 0
        {
            return None;
        }

        let dpi = GetDpiForWindow(hwnd);
        let scale = dpi as f32 / BASE_DPI;
        if scale == 0.0 {
            return None;
        }
        let top = if IsZoomed(hwnd) != 0 {
            // The maximized window's invisible frame extends past the screen. The top stays in
            // the client area so DWM can hit-test the caption buttons there.
            let visible_top = dwm_rect(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS)
                .map_or(outer.top + resize_border(hwnd), |bounds| bounds.top);
            (visible_top - origin.y).max(0) as f32 / scale
        } else {
            0.0
        };

        let mut insets =
            Insets { top, right: DEFAULT_BUTTON_WIDTH, button_height: DEFAULT_BUTTON_HEIGHT };
        if let Some(bounds) = dwm_rect(hwnd, DWMWA_CAPTION_BUTTON_BOUNDS) {
            let right = (origin.x + client.right - outer.left - bounds.left) as f32 / scale;
            let bottom = (outer.top + bounds.bottom - origin.y) as f32 / scale;
            if right > 0.0 && bottom > top {
                insets.right = right.ceil();
                insets.button_height = (bottom - top).ceil();
            }
        }
        Some(insets)
    }
}

fn hwnd(window: &dyn Window) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
        _ => None,
    }
}

unsafe fn has_caption(hwnd: HWND) -> bool {
    unsafe { GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION }
}

unsafe fn update_frame(hwnd: HWND) -> i32 {
    unsafe {
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
}

unsafe fn resize_border(hwnd: HWND) -> i32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

unsafe fn extend_frame(hwnd: HWND) -> bool {
    unsafe {
        let top = (DEFAULT_BUTTON_HEIGHT * GetDpiForWindow(hwnd) as f32 / BASE_DPI).ceil() as i32;
        let margins = MARGINS {
            cyTopHeight: if has_caption(hwnd) { top + resize_border(hwnd) } else { 0 },
            ..MARGINS::default()
        };
        DwmExtendFrameIntoClientArea(hwnd, &margins) >= 0
    }
}

unsafe fn dwm_rect(hwnd: HWND, attribute: i32) -> Option<RECT> {
    let mut rect = RECT::default();
    let result = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            attribute as u32,
            (&mut rect as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
    };
    (result >= 0 && rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    // SAFETY: Windows supplies a live HWND and message-specific parameters to the subclass.
    unsafe {
        match message {
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(window_proc), id);
            }
            WM_NCACTIVATE if has_caption(hwnd) => {
                // Keep Winit's activation handling while suppressing a legacy caption repaint.
                return DefSubclassProc(hwnd, message, wparam, -1);
            }
            WM_NCCALCSIZE if lparam != 0 && has_caption(hwnd) => {
                // Both forms start with the proposed client RECT. Keep the normal side and
                // bottom borders, and give their entire top counterpart to Iced.
                let rect = lparam as *mut RECT;
                let top = (*rect).top;
                DefSubclassProc(hwnd, message, wparam, lparam);
                (*rect).top = top;
                return 0;
            }
            WM_NCHITTEST if has_caption(hwnd) => return hit_test(hwnd, wparam, lparam),
            WM_NCMOUSEMOVE | WM_NCMOUSELEAVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONUP => {
                let mut result = 0;
                if DwmDefWindowProc(hwnd, message, wparam, lparam, &mut result) != 0 {
                    return result;
                }
            }
            _ => {}
        }
        let result = DefSubclassProc(hwnd, message, wparam, lparam);
        if matches!(message, WM_ACTIVATE | WM_DPICHANGED | WM_DWMCOMPOSITIONCHANGED)
            || (message == WM_STYLECHANGED && wparam as i32 == GWL_STYLE)
        {
            extend_frame(hwnd);
        }
        result
    }
}

unsafe fn hit_test(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        let mut caption_hit = 0;
        if DwmDefWindowProc(hwnd, WM_NCHITTEST, wparam, lparam, &mut caption_hit) != 0
            && matches!(caption_hit as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE)
        {
            return caption_hit;
        }

        let mut outer = RECT::default();
        if IsZoomed(hwnd) == 0
            && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME != 0
            && GetWindowRect(hwnd, &mut outer) != 0
        {
            // WM_NCHITTEST packs signed screen coordinates, including for secondary displays.
            let x = lparam as i16 as i32;
            let y = (lparam >> 16) as i16 as i32;
            let border = resize_border(hwnd);
            if y >= outer.top && y < outer.top + border {
                return (if x < outer.left + border {
                    HTTOPLEFT
                } else if x >= outer.right - border {
                    HTTOPRIGHT
                } else {
                    HTTOP
                }) as LRESULT;
            }
        }

        let hit = DefSubclassProc(hwnd, WM_NCHITTEST, wparam, lparam);
        // The old title and icon area now contains interactive Iced menus and drag spacers.
        match hit as u32 {
            HTCAPTION | HTSYSMENU => HTCLIENT as LRESULT,
            _ => hit,
        }
    }
}

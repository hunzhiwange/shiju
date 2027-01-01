//! Cross-platform native window backdrop bridge (macOS vibrancy / Liquid Glass,
//! Windows 11 DWM Mica / MicaAlt / Acrylic, and explicit unsupported fallback
//! on Linux / WASM).

#[cfg(target_os = "macos")]
pub(crate) const BACKDROP_VIEW_IDENTIFIER: &str = "shiju.window.backdrop";

/// Requested native OS window backdrop material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NativeWindowBackdrop {
    #[default]
    None,
    SidebarVibrancy,
    UnderWindowVibrancy,
    HudVibrancy,
    LiquidGlass,
    Mica,
    MicaAlt,
    Acrylic,
}

/// Outcome of attempting to apply or clear a native window backdrop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropApplyOutcome {
    Applied(NativeWindowBackdrop),
    Cleared,
    Unsupported(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BackdropPlatform {
    MacOs,
    Windows,
    Unsupported,
}

pub(crate) const fn current_backdrop_platform() -> BackdropPlatform {
    if cfg!(target_os = "macos") {
        BackdropPlatform::MacOs
    } else if cfg!(target_os = "windows") {
        BackdropPlatform::Windows
    } else {
        BackdropPlatform::Unsupported
    }
}

/// Returns whether the current platform supports native OS window backdrops.
pub const fn supports_native_backdrop() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
}

pub(crate) const fn normalize_backdrop_for_platform(
    requested: NativeWindowBackdrop,
    platform: BackdropPlatform,
) -> NativeWindowBackdrop {
    match platform {
        BackdropPlatform::MacOs => match requested {
            NativeWindowBackdrop::None => NativeWindowBackdrop::None,
            NativeWindowBackdrop::SidebarVibrancy => NativeWindowBackdrop::SidebarVibrancy,
            NativeWindowBackdrop::UnderWindowVibrancy
            | NativeWindowBackdrop::Mica
            | NativeWindowBackdrop::MicaAlt => NativeWindowBackdrop::UnderWindowVibrancy,
            NativeWindowBackdrop::HudVibrancy | NativeWindowBackdrop::Acrylic => {
                NativeWindowBackdrop::HudVibrancy
            }
            NativeWindowBackdrop::LiquidGlass => NativeWindowBackdrop::LiquidGlass,
        },
        BackdropPlatform::Windows => match requested {
            NativeWindowBackdrop::None => NativeWindowBackdrop::None,
            NativeWindowBackdrop::Mica
            | NativeWindowBackdrop::SidebarVibrancy
            | NativeWindowBackdrop::UnderWindowVibrancy => NativeWindowBackdrop::Mica,
            NativeWindowBackdrop::MicaAlt => NativeWindowBackdrop::MicaAlt,
            NativeWindowBackdrop::Acrylic
            | NativeWindowBackdrop::HudVibrancy
            | NativeWindowBackdrop::LiquidGlass => NativeWindowBackdrop::Acrylic,
        },
        BackdropPlatform::Unsupported => NativeWindowBackdrop::None,
    }
}

/// Normalizes a cross-platform backdrop request to the material supported by
/// the current operating system.
pub const fn effective_backdrop_for_platform(
    requested: NativeWindowBackdrop,
) -> NativeWindowBackdrop {
    normalize_backdrop_for_platform(requested, current_backdrop_platform())
}

/// Applies or clears the requested native window backdrop on the given window.
pub fn apply_window_backdrop(
    handle: &dyn iced::window::Window,
    backdrop: NativeWindowBackdrop,
    dark: bool,
) -> Result<BackdropApplyOutcome, String> {
    #[cfg(target_os = "macos")]
    {
        apply_window_backdrop_macos(handle, backdrop, dark)
    }
    #[cfg(target_os = "windows")]
    {
        apply_window_backdrop_windows(handle, backdrop, dark)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        apply_window_backdrop_unsupported(handle, backdrop, dark)
    }
}

/// Safely probes at runtime whether macOS 26+ `NSGlassEffectView` is available
/// without hard-linking any SDK-gated symbols.
#[cfg(target_os = "macos")]
pub fn macos_glass_effect_class_available() -> bool {
    macos_glass_effect_class().is_some()
}

#[cfg(target_os = "macos")]
fn macos_glass_effect_class() -> Option<&'static objc2::runtime::AnyClass> {
    let cls = objc2::runtime::AnyClass::get(c"NSGlassEffectView")?;
    cls.responds_to(objc2::sel!(initWithFrame:)).then_some(cls)
}

#[cfg(target_os = "macos")]
pub(crate) fn macos_visual_effect_material(
    backdrop: NativeWindowBackdrop,
) -> Option<objc2_app_kit::NSVisualEffectMaterial> {
    use objc2_app_kit::NSVisualEffectMaterial;

    match normalize_backdrop_for_platform(backdrop, BackdropPlatform::MacOs) {
        NativeWindowBackdrop::None => None,
        NativeWindowBackdrop::SidebarVibrancy => Some(NSVisualEffectMaterial::Sidebar),
        NativeWindowBackdrop::UnderWindowVibrancy | NativeWindowBackdrop::LiquidGlass => {
            Some(NSVisualEffectMaterial::UnderWindowBackground)
        }
        NativeWindowBackdrop::HudVibrancy => Some(NSVisualEffectMaterial::HUDWindow),
        _ => Some(NSVisualEffectMaterial::UnderWindowBackground),
    }
}

#[cfg(target_os = "macos")]
fn is_backdrop_view(view: &objc2_app_kit::NSView) -> bool {
    use objc2_app_kit::NSUserInterfaceItemIdentification;

    view.identifier().is_some_and(|id| id.to_string() == BACKDROP_VIEW_IDENTIFIER)
}

#[cfg(target_os = "macos")]
fn find_backdrop_views(
    container: &objc2_app_kit::NSView,
) -> Vec<objc2::rc::Retained<objc2_app_kit::NSView>> {
    let subviews = container.subviews();
    let mut matches = Vec::new();
    for index in 0..subviews.count() {
        let subview = subviews.objectAtIndex(index);
        if is_backdrop_view(&subview) {
            matches.push(subview);
        }
    }
    matches
}

#[cfg(target_os = "macos")]
fn remove_backdrop_views(container: &objc2_app_kit::NSView) {
    for view in find_backdrop_views(container) {
        view.removeFromSuperview();
    }
}

#[cfg(target_os = "macos")]
fn apply_macos_glass_effect_view(
    container: &objc2_app_kit::NSView,
    target_frame: objc2_foundation::NSRect,
    relative_to: Option<&objc2_app_kit::NSView>,
    appearance: Option<&objc2_app_kit::NSAppearance>,
) -> bool {
    use objc2::ffi::NSInteger;
    use objc2::rc::{Allocated, Retained};
    use objc2::runtime::NSObjectProtocol;
    use objc2::{ClassType, msg_send, sel};
    use objc2_app_kit::{
        NSAppearanceCustomization, NSAutoresizingMaskOptions, NSUserInterfaceItemIdentification,
        NSView, NSWindowOrderingMode,
    };
    use objc2_foundation::NSString;

    let Some(glass_cls) = macos_glass_effect_class() else {
        return false;
    };

    let existing_views = find_backdrop_views(container);
    let mut reused: Option<Retained<NSView>> = None;
    for view in existing_views {
        if reused.is_none() && view.isKindOfClass(glass_cls) {
            reused = Some(view);
        } else {
            view.removeFromSuperview();
        }
    }

    let glass_view = if let Some(existing) = reused {
        existing.setFrame(target_frame);
        existing.setHidden(false);
        existing
    } else {
        let allocated: Allocated<NSView> = unsafe { msg_send![glass_cls, alloc] };
        let created: Option<Retained<NSView>> =
            unsafe { msg_send![allocated, initWithFrame: target_frame] };
        let Some(view) = created else {
            return false;
        };
        if !view.isKindOfClass(NSView::class()) {
            return false;
        }
        let identifier = NSString::from_str(BACKDROP_VIEW_IDENTIFIER);
        view.setIdentifier(Some(&identifier));
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        container.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Below, relative_to);
        view
    };

    glass_view.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    glass_view.setAppearance(appearance);
    if glass_view.respondsToSelector(sel!(setStyle:)) {
        let style: NSInteger = 0; // NSGlassEffectViewStyleRegular
        let _: () = unsafe { msg_send![&*glass_view, setStyle: style] };
    }
    true
}

#[cfg(target_os = "macos")]
fn apply_window_backdrop_macos(
    handle: &dyn iced::window::Window,
    backdrop: NativeWindowBackdrop,
    dark: bool,
) -> Result<BackdropApplyOutcome, String> {
    use iced::window::raw_window_handle::RawWindowHandle;
    use objc2::MainThreadOnly;
    use objc2::rc::Retained;
    use objc2_app_kit::{
        NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
        NSAutoresizingMaskOptions, NSColor, NSUserInterfaceItemIdentification, NSView,
        NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
        NSVisualEffectView, NSWindowOrderingMode,
    };
    use objc2_foundation::NSString;

    let mtm =
        objc2::MainThreadMarker::new().ok_or_else(|| "窗口材质更新必须在主线程执行".to_string())?;
    let raw = handle.window_handle().map_err(|_| "无法读取原生窗口句柄".to_string())?;
    let RawWindowHandle::AppKit(raw) = raw.as_raw() else {
        return Err("当前窗口不是 AppKit 窗口".to_string());
    };
    let content_view = unsafe { raw.ns_view.cast::<NSView>().as_ref() };
    let window = content_view.window().ok_or_else(|| "原生视图尚未关联 NSWindow".to_string())?;

    let appearance_name =
        unsafe { if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
    let appearance = NSAppearance::appearanceNamed(appearance_name);
    window.setAppearance(appearance.as_deref());

    let host_superview = unsafe { content_view.superview() };
    let effective = effective_backdrop_for_platform(backdrop);
    if effective == NativeWindowBackdrop::None {
        if let Some(superview) = host_superview.as_deref() {
            remove_backdrop_views(superview);
        }
        remove_backdrop_views(content_view);
        window.setOpaque(true);
        window.setBackgroundColor(Some(&NSColor::windowBackgroundColor()));
        return Ok(BackdropApplyOutcome::Cleared);
    }

    window.setOpaque(false);
    window.setBackgroundColor(Some(&NSColor::clearColor()));

    let (container, target_frame, relative_to) = if let Some(superview) = host_superview.as_deref()
    {
        remove_backdrop_views(content_view);
        (superview, content_view.frame(), Some(content_view))
    } else {
        (content_view, content_view.bounds(), None)
    };

    if effective == NativeWindowBackdrop::LiquidGlass
        && apply_macos_glass_effect_view(
            container,
            target_frame,
            relative_to,
            appearance.as_deref(),
        )
    {
        return Ok(BackdropApplyOutcome::Applied(NativeWindowBackdrop::LiquidGlass));
    }

    let applied_backdrop = if effective == NativeWindowBackdrop::LiquidGlass {
        NativeWindowBackdrop::UnderWindowVibrancy
    } else {
        effective
    };
    let material = macos_visual_effect_material(applied_backdrop)
        .unwrap_or(NSVisualEffectMaterial::UnderWindowBackground);

    let existing_views = find_backdrop_views(container);
    let mut reused: Option<Retained<NSVisualEffectView>> = None;
    for view in existing_views {
        if reused.is_none() {
            match view.downcast::<NSVisualEffectView>() {
                Ok(vev) => {
                    reused = Some(vev);
                    continue;
                }
                Err(other) => {
                    other.removeFromSuperview();
                }
            }
        } else {
            view.removeFromSuperview();
        }
    }

    if let Some(vev) = reused {
        vev.setFrame(target_frame);
        vev.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        vev.setMaterial(material);
        vev.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        vev.setState(NSVisualEffectState::FollowsWindowActiveState);
        vev.setAppearance(appearance.as_deref());
        vev.setHidden(false);
    } else {
        let vev = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), target_frame);
        let identifier = NSString::from_str(BACKDROP_VIEW_IDENTIFIER);
        vev.setIdentifier(Some(&identifier));
        vev.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        vev.setMaterial(material);
        vev.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        vev.setState(NSVisualEffectState::FollowsWindowActiveState);
        vev.setAppearance(appearance.as_deref());
        container.addSubview_positioned_relativeTo(&vev, NSWindowOrderingMode::Below, relative_to);
    }

    Ok(BackdropApplyOutcome::Applied(applied_backdrop))
}

#[cfg(target_os = "windows")]
pub(crate) fn windows_dwm_backdrop_type(
    backdrop: NativeWindowBackdrop,
) -> windows_sys::Win32::Graphics::Dwm::DWM_SYSTEMBACKDROP_TYPE {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMSBT_TABBEDWINDOW, DWMSBT_TRANSIENTWINDOW,
    };

    match normalize_backdrop_for_platform(backdrop, BackdropPlatform::Windows) {
        NativeWindowBackdrop::None => DWMSBT_NONE,
        NativeWindowBackdrop::Mica => DWMSBT_MAINWINDOW,
        NativeWindowBackdrop::MicaAlt => DWMSBT_TABBEDWINDOW,
        NativeWindowBackdrop::Acrylic => DWMSBT_TRANSIENTWINDOW,
        _ => DWMSBT_MAINWINDOW,
    }
}

#[cfg(target_os = "windows")]
fn apply_window_backdrop_windows(
    handle: &dyn iced::window::Window,
    backdrop: NativeWindowBackdrop,
    dark: bool,
) -> Result<BackdropApplyOutcome, String> {
    use windows_sys::Win32::Graphics::Dwm::{
        DWM_SYSTEMBACKDROP_TYPE, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
        DwmSetWindowAttribute,
    };
    use windows_sys::core::BOOL;

    let hwnd = crate::windows_title_bar::hwnd(handle)
        .ok_or_else(|| "当前窗口没有可用的 Win32 句柄".to_string())?;
    let effective = effective_backdrop_for_platform(backdrop);
    let dark_mode: BOOL = i32::from(dark);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark_mode as *const BOOL).cast(),
            size_of::<BOOL>() as u32,
        );
    }

    let backdrop_type: DWM_SYSTEMBACKDROP_TYPE = windows_dwm_backdrop_type(effective);
    let hr = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            (&backdrop_type as *const DWM_SYSTEMBACKDROP_TYPE).cast(),
            size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        )
    };
    if hr < 0 {
        return Ok(BackdropApplyOutcome::Unsupported("当前 Windows 版本不支持 DWM 系统背景材质"));
    }

    if effective == NativeWindowBackdrop::None {
        Ok(BackdropApplyOutcome::Cleared)
    } else {
        Ok(BackdropApplyOutcome::Applied(effective))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn apply_window_backdrop_unsupported(
    _handle: &dyn iced::window::Window,
    _backdrop: NativeWindowBackdrop,
    _dark: bool,
) -> Result<BackdropApplyOutcome, String> {
    Ok(BackdropApplyOutcome::Unsupported("当前平台不支持原生窗口毛玻璃"))
}

#[cfg(test)]
#[path = "window_backdrop_tests.rs"]
mod tests;

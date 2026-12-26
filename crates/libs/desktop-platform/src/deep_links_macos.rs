use std::cell::Cell;
use std::ffi::{c_char, c_void};
use std::sync::{Mutex, Once, OnceLock};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Sel};
use objc2::{MainThreadOnly, class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSApplicationDelegateReply, NSMenu, NSMenuItem};
use objc2_foundation::{NSArray, NSString};

thread_local! {
    static REOPEN_REQUESTED: Cell<bool> = const { Cell::new(false) };
}

static DOCK_MENU_TARGET: OnceLock<usize> = OnceLock::new();
static DOCK_MENU_LOCALE: Mutex<config_ui::DesktopLocale> =
    Mutex::new(config_ui::DesktopLocale::SimplifiedChinese);

pub fn set_dock_menu_locale(locale: config_ui::DesktopLocale) {
    if let Ok(mut guard) = DOCK_MENU_LOCALE.lock() {
        *guard = locale;
    }
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_allocateClassPair(superclass: *const AnyClass, name: *const c_char, extra: usize) -> *mut AnyClass;
    fn objc_registerClassPair(class: *mut AnyClass);
    fn class_addMethod(class: *mut AnyClass, selector: Sel, implementation: *const c_void, types: *const c_char) -> bool;
}

unsafe extern "C" fn receive_url(
    _this: *mut AnyObject,
    _selector: Sel,
    event: *mut AnyObject,
    _reply: *mut AnyObject,
) {
    if event.is_null() { return; }
    unsafe {
        let descriptor: *mut AnyObject = msg_send![event, paramDescriptorForKeyword: 0x2d2d2d2du32];
        if descriptor.is_null() { return; }
        let value: *mut NSString = msg_send![descriptor, stringValue];
        if value.is_null() { return; }
        let url = (&*value).to_string();
        if super::receive_arguments(&[url]).is_err() {
            tracing::error!("failed to retain desktop URL event");
        }
    }
}

unsafe extern "C" fn receive_documents(
    _this: *mut AnyObject,
    _selector: Sel,
    app: &NSApplication,
    filenames: &NSArray<NSString>,
) {
    let paths = (0..filenames.count())
        .map(|index| filenames.objectAtIndex(index).to_string())
        .collect();
    let reply = match super::super::single_instance::queue_open_files(paths) {
        Ok(()) => NSApplicationDelegateReply::Success,
        Err(_) => {
            tracing::error!("failed to retain desktop document event");
            NSApplicationDelegateReply::Failure
        }
    };
    app.replyToOpenOrPrint(reply);
}

unsafe extern "C" fn receive_reopen(
    _this: *mut AnyObject,
    _selector: Sel,
    _app: &NSApplication,
    _has_visible_windows: Bool,
) -> Bool {
    REOPEN_REQUESTED.set(true);
    Bool::YES
}

fn dock_menu_target() -> &'static AnyObject {
    let addr = *DOCK_MENU_TARGET.get_or_init(|| unsafe {
        let class = objc_allocateClassPair(class!(NSObject), c"ShiJuDockMenuTarget".as_ptr(), 0);
        assert!(!class.is_null(), "could not allocate dock menu target class");
        let selector = sel!(shijuNewWindow:);
        assert!(class_addMethod(
            class,
            selector,
            new_window_action as *const () as *const c_void,
            c"v@:@".as_ptr(),
        ));
        objc_registerClassPair(class);
        let target: *mut AnyObject = msg_send![&*class, new];
        assert!(!target.is_null(), "could not allocate dock menu target");
        target as usize
    });
    unsafe { &*(addr as *const AnyObject) }
}

unsafe extern "C" fn new_window_action(
    _this: *mut AnyObject,
    _selector: Sel,
    _sender: *mut NSMenuItem,
) {
    if let Err(error) = super::super::single_instance::queue_window_open_request(
        super::super::single_instance::SecondaryWindowTarget::default(),
    ) {
        tracing::error!(%error, "failed to queue new window request from Dock menu");
        return;
    }
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        app.unhide(None);
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
    }
}

unsafe extern "C" fn receive_dock_menu(
    _this: *mut AnyObject,
    _selector: Sel,
    _app: &NSApplication,
) -> *mut NSMenu {
    let Some(mtm) = objc2::MainThreadMarker::new() else {
        return std::ptr::null_mut();
    };
    let locale = DOCK_MENU_LOCALE
        .lock()
        .map(|guard| *guard)
        .unwrap_or(config_ui::DesktopLocale::SimplifiedChinese);
    let label = desktop_i18n::I18n::new(locale).__("新建窗口");

    let menu = NSMenu::new(mtm);
    let title = NSString::from_str(label);
    let empty = NSString::from_str("");
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &title,
            Some(sel!(shijuNewWindow:)),
            &empty,
        )
    };
    unsafe {
        item.setTarget(Some(dock_menu_target()));
    }
    menu.addItem(&item);
    Retained::autorelease_return(menu)
}

pub fn take_reopen_request() -> bool {
    REOPEN_REQUESTED.replace(false)
}

pub fn install_url_handler() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| unsafe {
        let main_thread = objc2::MainThreadMarker::new().expect("Apple Events require the main thread");
        let _app = NSApplication::sharedApplication(main_thread);
        let class = objc_allocateClassPair(class!(NSObject), c"ShiJuURLReceiver".as_ptr(), 0);
        assert!(!class.is_null(), "could not allocate URL receiver class");
        let selector = sel!(handleGetURL:withReplyEvent:);
        assert!(class_addMethod(class, selector, receive_url as *const () as *const c_void, c"v@:@@".as_ptr()));
        objc_registerClassPair(class);
        let target: *mut AnyObject = msg_send![&*class, new];
        assert!(!target.is_null(), "could not allocate URL receiver");
        let manager: *mut AnyObject = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        let _: () = msg_send![manager,
            setEventHandler: target,
            andSelector: selector,
            forEventClass: 0x4755524cu32,
            andEventID: 0x4755524cu32
        ];
    });
}

pub fn install_application_delegate_handlers() {
    let main_thread = objc2::MainThreadMarker::new().expect("AppKit requires the main thread");
    let app = NSApplication::sharedApplication(main_thread);
    let Some(delegate) = app.delegate() else {
        tracing::error!("cannot install desktop handlers without an AppKit delegate");
        return;
    };
    let delegate: &AnyObject = (*delegate).as_ref();
    let installed = unsafe {
        class_addMethod(
            std::ptr::from_ref(delegate.class()).cast_mut(),
            sel!(application:openFiles:),
            receive_documents as *const () as *const c_void,
            c"v@:@@".as_ptr(),
        )
    };
    if !installed {
        tracing::warn!("AppKit delegate already implements application:openFiles:");
    }

    let reopen_encoding = if cfg!(target_arch = "aarch64") { c"B@:@B" } else { c"c@:@c" };
    let installed = unsafe {
        class_addMethod(
            std::ptr::from_ref(delegate.class()).cast_mut(),
            sel!(applicationShouldHandleReopen:hasVisibleWindows:),
            receive_reopen as *const () as *const c_void,
            reopen_encoding.as_ptr(),
        )
    };
    if !installed {
        tracing::warn!(
            "AppKit delegate already implements applicationShouldHandleReopen:hasVisibleWindows:"
        );
    }

    let installed = unsafe {
        class_addMethod(
            std::ptr::from_ref(delegate.class()).cast_mut(),
            sel!(applicationDockMenu:),
            receive_dock_menu as *const () as *const c_void,
            c"@@:@".as_ptr(),
        )
    };
    if !installed {
        tracing::warn!("AppKit delegate already implements applicationDockMenu:");
    }
}

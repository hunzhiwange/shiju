//! The signed helper asks the local macOS user over the authenticated launcher channel.

use super::ApplicationApproval;
use crate::{
    host::{read_frame, write_frame},
    native::approval_target,
};
use std::{ffi::c_void, io, ptr, time::Duration};
use tokio::{
    io::AsyncReadExt,
    net::UnixStream,
    time::{Instant, timeout},
};
use vw_api_computer_control::{ComputerControlTarget, ControlErrorCode};

type Cf = *const c_void;
const APPROVAL_TIMEOUT: Duration = Duration::from_secs(30);
const MACH_RCV_TIMED_OUT: i32 = 0x1000_4003;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFUserNotificationAlertHeaderKey: Cf;
    static kCFUserNotificationAlertMessageKey: Cf;
    static kCFUserNotificationDefaultButtonTitleKey: Cf;
    static kCFUserNotificationAlternateButtonTitleKey: Cf;
    static kCFUserNotificationOtherButtonTitleKey: Cf;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFRelease(object: Cf);
    fn CFLocaleCopyPreferredLanguages() -> Cf;
    fn CFArrayGetCount(array: Cf) -> isize;
    fn CFArrayGetValueAtIndex(array: Cf, index: isize) -> Cf;
    fn CFStringHasPrefix(string: Cf, prefix: Cf) -> u8;
    fn CFStringCreateWithCharacters(allocator: Cf, text: *const u16, length: isize) -> Cf;
    fn CFDictionaryCreate(
        allocator: Cf,
        keys: *const Cf,
        values: *const Cf,
        length: isize,
        key_callbacks: Cf,
        value_callbacks: Cf,
    ) -> Cf;
    fn CFUserNotificationCreate(
        allocator: Cf,
        timeout: f64,
        flags: usize,
        status: *mut i32,
        values: Cf,
    ) -> Cf;
    fn CFUserNotificationReceiveResponse(notification: Cf, timeout: f64, flags: *mut usize) -> i32;
    fn CFUserNotificationCancel(notification: Cf) -> i32;
}

struct Owned(Cf);
impl Owned {
    fn new(value: Cf) -> Result<Self, ControlErrorCode> {
        if value.is_null() { Err(ControlErrorCode::BackendFailure) } else { Ok(Self(value)) }
    }
    fn string(text: &str) -> Result<Self, ControlErrorCode> {
        let units = text.encode_utf16().collect::<Vec<_>>();
        // SAFETY: CF copies the live UTF-16 buffer.
        Self::new(unsafe {
            CFStringCreateWithCharacters(ptr::null(), units.as_ptr(), units.len() as isize)
        })
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            CFRelease(self.0);
        }
    }
}

struct Notification {
    reference: Owned,
}
impl Drop for Notification {
    fn drop(&mut self) {
        unsafe {
            CFUserNotificationCancel(self.reference.0);
        }
    }
}

fn labels() -> [&'static str; 5] {
    // SAFETY: Preferred languages returns an owned array of locale strings.
    let languages = Owned::new(unsafe { CFLocaleCopyPreferredLanguages() });
    let has_prefix = |prefix| {
        let (Ok(languages), Ok(prefix)) = (&languages, Owned::string(prefix)) else { return false };
        unsafe {
            CFArrayGetCount(languages.0) > 0
                && CFStringHasPrefix(CFArrayGetValueAtIndex(languages.0, 0), prefix.0) != 0
        }
    };
    if ["zh-Hant", "zh-TW", "zh-HK", "zh-MO"].into_iter().any(has_prefix) {
        ["允許 ShiJu 操控此應用程式？", "應用程式", "拒絕", "允許本次", "始終允許"]
    } else if has_prefix("zh") {
        ["允许 ShiJu 操控此应用？", "应用", "拒绝", "允许本次", "始终允许"]
    } else {
        ["Allow ShiJu to control this app?", "Application", "Decline", "Allow Once", "Always Allow"]
    }
}

fn notification(bundle_id: &str) -> Result<Notification, ControlErrorCode> {
    let [title, app, decline, once, always] = labels();
    let strings = [title, &format!("{app}\n{bundle_id}"), decline, once, always]
        .into_iter()
        .map(Owned::string)
        .collect::<Result<Vec<_>, _>>()?;
    let values = strings.iter().map(|value| value.0).collect::<Vec<_>>();
    // SAFETY: The dictionary retains the five CF strings. The system owns the dialog.
    unsafe {
        let keys = [
            kCFUserNotificationAlertHeaderKey,
            kCFUserNotificationAlertMessageKey,
            kCFUserNotificationDefaultButtonTitleKey,
            kCFUserNotificationAlternateButtonTitleKey,
            kCFUserNotificationOtherButtonTitleKey,
        ];
        let dictionary = Owned::new(CFDictionaryCreate(
            ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            keys.len() as isize,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        ))?;
        let mut status = 0;
        let notification = Notification {
            reference: Owned::new(CFUserNotificationCreate(
                ptr::null(),
                APPROVAL_TIMEOUT.as_secs_f64(),
                0,
                &mut status,
                dictionary.0,
            ))?,
        };
        if status != 0 {
            return Err(ControlErrorCode::BackendFailure);
        }
        Ok(notification)
    }
}

async fn ask(
    channel: &mut UnixStream,
    target: ComputerControlTarget,
) -> Result<ApplicationApproval, ControlErrorCode> {
    let application = approval_target(&target)?;
    let deadline = Instant::now() + APPROVAL_TIMEOUT;
    let notification = notification(&application.bundle_id)?;
    let mut input = [0; 1];
    while Instant::now() < deadline {
        let mut response = 0;
        // SAFETY: The helper owns this notification on its single runtime thread.
        let status = unsafe {
            CFUserNotificationReceiveResponse(notification.reference.0, 0.1, &mut response)
        };
        if status == 0 {
            let decision = match response {
                0 => ApplicationApproval::Declined,
                1 => ApplicationApproval::Once,
                2 => ApplicationApproval::Always,
                3 => ApplicationApproval::TimedOut,
                _ => return Err(ControlErrorCode::BackendFailure),
            };
            if matches!(decision, ApplicationApproval::Once | ApplicationApproval::Always)
                && approval_target(&target)? != application
            {
                return Err(ControlErrorCode::TargetChanged);
            }
            return Ok(decision);
        }
        if status != MACH_RCV_TIMED_OUT {
            return Err(ControlErrorCode::BackendFailure);
        }
        if timeout(Duration::from_millis(1), channel.read(&mut input)).await.is_ok() {
            return Err(ControlErrorCode::Cancelled);
        }
    }
    Ok(ApplicationApproval::TimedOut)
}

pub async fn serve(channel: &mut UnixStream) -> io::Result<()> {
    let target = read_frame(channel).await?;
    let decision = ask(channel, target).await;
    write_frame(channel, &decision).await
}

pub async fn request(
    target: &ComputerControlTarget,
) -> Result<ApplicationApproval, ControlErrorCode> {
    let executable = super::executable().map_err(|_| ControlErrorCode::Disconnected)?;
    let mut channel = super::macos::launch(&executable, "--approve-application")
        .await
        .map_err(|_| ControlErrorCode::Disconnected)?;
    write_frame(&mut channel, target).await.map_err(|_| ControlErrorCode::Disconnected)?;
    // Frame reads have a shorter I/O deadline than the user's decision window.
    timeout(APPROVAL_TIMEOUT + Duration::from_secs(2), channel.readable())
        .await
        .map_err(|_| ControlErrorCode::Cancelled)?
        .map_err(|_| ControlErrorCode::Disconnected)?;
    read_frame(&mut channel).await.map_err(|_| ControlErrorCode::Disconnected)?
}

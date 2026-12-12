use anyhow::{Context, Result, bail};
use block2::RcBlock;
use objc2::{
    msg_send,
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_foundation::NSString;

use super::{Permission, PermissionStatus};

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeAudio: *const NSString;
}
#[link(name = "Speech", kind = "framework")]
unsafe extern "C" {
    #[link_name = "OBJC_CLASS_$_SFSpeechRecognizer"]
    static SPEECH_RECOGNIZER: AnyClass;
}
pub fn speech_class() -> &'static AnyClass {
    unsafe { &SPEECH_RECOGNIZER }
}
#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDCheckAccess(request_type: u32) -> u32;
    fn IOHIDRequestAccess(request_type: u32) -> bool;
}
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

pub(super) fn query(permission: Permission) -> PermissionStatus {
    unsafe {
        match permission {
            Permission::SpeechRecognition => {
                let status: isize = msg_send![speech_class(), authorizationStatus];
                match status {
                    0 => PermissionStatus::NotDetermined,
                    1 => PermissionStatus::Denied,
                    2 => PermissionStatus::Restricted,
                    3 => PermissionStatus::Granted,
                    _ => PermissionStatus::Unknown,
                }
            }
            Permission::Microphone => {
                let Some(class) = AnyClass::get(c"AVCaptureDevice") else {
                    return PermissionStatus::Unsupported;
                };
                let status: isize =
                    msg_send![class, authorizationStatusForMediaType: &*AVMediaTypeAudio];
                match status {
                    0 => PermissionStatus::NotDetermined,
                    1 => PermissionStatus::Restricted,
                    2 => PermissionStatus::Denied,
                    3 => PermissionStatus::Granted,
                    _ => PermissionStatus::Unknown,
                }
            }
            Permission::InputMonitoring => match IOHIDCheckAccess(1) {
                0 => PermissionStatus::Granted,
                1 => PermissionStatus::Denied,
                _ => PermissionStatus::Unknown,
            },
            Permission::Accessibility => {
                if AXIsProcessTrusted() != 0 {
                    PermissionStatus::Granted
                } else {
                    PermissionStatus::Unknown
                }
            }
            Permission::ScreenRecording => {
                if CGPreflightScreenCaptureAccess() {
                    PermissionStatus::Granted
                } else {
                    PermissionStatus::Unknown
                }
            }
        }
    }
}

pub fn has_usage_description(key: &str) -> bool {
    let (Some(bundle_class), Some(string_class)) =
        (AnyClass::get(c"NSBundle"), AnyClass::get(c"NSString"))
    else {
        return false;
    };
    unsafe {
        let bundle: *mut AnyObject = msg_send![bundle_class, mainBundle];
        if bundle.is_null() {
            return false;
        }
        let value: *mut AnyObject =
            msg_send![bundle, objectForInfoDictionaryKey: &*NSString::from_str(key)];
        if value.is_null() {
            return false;
        }
        let is_string: Bool = msg_send![value, isKindOfClass: string_class];
        if !is_string.as_bool() {
            return false;
        }
        let length: usize = msg_send![value, length];
        length > 0
    }
}

pub(super) fn request(permission: Permission) -> Result<()> {
    unsafe {
        match permission {
            Permission::SpeechRecognition => {
                if !has_usage_description("NSSpeechRecognitionUsageDescription") {
                    bail!(
                        "Speech authorization requires a bundled app with NSSpeechRecognitionUsageDescription"
                    );
                }
                let callback = RcBlock::new(|_status: isize| {});
                let _: () = msg_send![speech_class(), requestAuthorization: &*callback];
            }
            Permission::Microphone => {
                let class =
                    AnyClass::get(c"AVCaptureDevice").context("AVCaptureDevice unavailable")?;
                if !has_usage_description("NSMicrophoneUsageDescription") {
                    bail!(
                        "Microphone permission requires a bundled app with NSMicrophoneUsageDescription"
                    );
                }
                let callback = RcBlock::new(|_granted: Bool| {});
                let _: () = msg_send![class, requestAccessForMediaType: &*AVMediaTypeAudio, completionHandler: &*callback];
            }
            Permission::InputMonitoring => {
                let _ = IOHIDRequestAccess(1);
            }
            Permission::Accessibility => return open_settings(permission),
            Permission::ScreenRecording => {
                let _ = CGRequestScreenCaptureAccess();
            }
        }
    }
    Ok(())
}

pub(super) fn open_settings(permission: Permission) -> Result<()> {
    let pane = match permission {
        Permission::Microphone => "Privacy_Microphone",
        Permission::SpeechRecognition => "Privacy_SpeechRecognition",
        Permission::InputMonitoring => "Privacy_ListenEvent",
        Permission::Accessibility => "Privacy_Accessibility",
        Permission::ScreenRecording => "Privacy_ScreenCapture",
    };
    open::that(format!("x-apple.systempreferences:com.apple.preference.security?{pane}"))
        .context("Cannot open macOS privacy settings")
}

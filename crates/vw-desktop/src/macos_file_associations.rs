//! Remove duplicate Open With registrations left by ShiJu packaging artifacts.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::{NSArray, NSString, NSURL};

const BUNDLE_ID: &str = "com.rsung.shiju";
const BUNDLE_NAME: &str = "ShiJu.app";
const APPLICATIONS: &str = "/Applications";
const LSREGISTER: &str = concat!(
    "/System/Library/Frameworks/CoreServices.framework/Frameworks/",
    "LaunchServices.framework/Support/lsregister",
);

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    // The AppKit replacement is only available starting in macOS 12.
    #[link_name = "LSCopyApplicationURLsForBundleIdentifier"]
    fn copy_application_urls(id: *const c_void, error: *mut *const c_void) -> *mut c_void;
}

pub(super) fn prune_packaging_registrations() {
    if let Err(error) = std::thread::Builder::new()
        .name("shiju-file-associations".into())
        .spawn(|| autoreleasepool(|_| prune()))
    {
        tracing::debug!(%error, "could not start macOS file association cleanup");
    }
}

fn prune() {
    let id = NSString::from_str(BUNDLE_ID);
    let current = NSRunningApplication::currentApplication();
    if current.bundleIdentifier().as_deref() != Some(&*id) {
        return;
    }
    let Some(installed) = current.bundleURL().and_then(|url| url.to_file_path()) else {
        return;
    };
    if !is_installed_bundle(&installed, std::env::home_dir().as_deref()) {
        return;
    }

    // SAFETY: NSString and CFString are toll-free bridged. On success this Copy
    // API transfers a retained CFArray of CFURLs, bridged to NSArray of NSURLs.
    let candidates = unsafe {
        let urls = copy_application_urls(Retained::as_ptr(&id).cast(), std::ptr::null_mut());
        Retained::<NSArray<NSURL>>::from_raw(urls.cast())
    };
    let Some(candidates) = candidates else { return };
    let running_paths: Vec<PathBuf> =
        NSRunningApplication::runningApplicationsWithBundleIdentifier(&id)
            .to_vec()
            .into_iter()
            .filter_map(|app| app.bundleURL()?.to_file_path()?.canonicalize().ok())
            .collect();
    let Ok(installed) = installed.canonicalize() else { return };

    for path in candidates.to_vec().into_iter().filter_map(|url| url.to_file_path()) {
        if path == installed || running_paths.contains(&path) || !is_packaging_copy(&path) {
            continue;
        }
        // Skip aliases and symlinks so lsregister always receives the artifact itself.
        if path.canonicalize().ok().as_ref() != Some(&path) {
            continue;
        }
        match Command::new(LSREGISTER)
            .arg("-u")
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            Ok(status) if status.success() => {}
            Ok(status) => tracing::debug!(%status, "could not unregister a ShiJu packaging copy"),
            Err(error) => {
                tracing::debug!(%error, "could not run macOS application unregister tool")
            }
        }
    }
}

fn is_installed_bundle(path: &Path, home: Option<&Path>) -> bool {
    path == Path::new(APPLICATIONS).join(BUNDLE_NAME)
        || home.is_some_and(|home| path == home.join("Applications").join(BUNDLE_NAME))
}

fn is_packaging_copy(path: &Path) -> bool {
    if path.file_name().and_then(|name| name.to_str()) != Some(BUNDLE_NAME) {
        return false;
    }
    if let Some(volume) = installer_volume(path) {
        return std::fs::read_link(volume.join("Applications")).ok().as_deref()
            == Some(Path::new(APPLICATIONS));
    }
    if path.ends_with("dist/macos/dmg-stage/ShiJu.app") {
        return path.ancestors().nth(4).is_some_and(is_packaging_checkout);
    }
    path.ends_with("bundle/osx/ShiJu.app")
        && path.ancestors().skip(4).take(3).any(|dir| {
            dir.file_name().is_some_and(|name| name == "target")
                && dir.parent().is_some_and(is_packaging_checkout)
        })
}

fn installer_volume(path: &Path) -> Option<&Path> {
    let volume = path.parent()?;
    if volume.parent()? != Path::new("/Volumes") {
        return None;
    }
    let name = volume.file_name()?.to_str()?;
    let is_shiju = name == "ShiJu"
        || name.strip_prefix("ShiJu ").is_some_and(|suffix| {
            !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
        });
    is_shiju.then_some(volume)
}

fn is_packaging_checkout(path: &Path) -> bool {
    path.join("scripts/bundle_macos.sh").is_file()
}

#[cfg(test)]
#[path = "macos_file_associations_tests.rs"]
mod tests;

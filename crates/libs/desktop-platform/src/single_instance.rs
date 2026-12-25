use std::io;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

#[cfg(unix)]
#[path = "single_instance_unix.rs"]
mod platform;
#[cfg(windows)]
#[path = "single_instance_windows.rs"]
mod platform;

pub use platform::InstanceGuard;

const MAX_REQUEST: usize = 16 * 1024;
static OPEN_FILES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static SECONDARY_WINDOW: OnceLock<bool> = OnceLock::new();
static SECONDARY_TARGET: Mutex<Option<SecondaryWindowTarget>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SecondaryWindowTarget {
    pub project: Option<String>,
    pub session: Option<String>,
}

pub fn parse_secondary_window_args(args: &[String]) -> Option<SecondaryWindowTarget> {
    let mut is_new_window = false;
    let mut project = None;
    let mut session = None;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--new-window" => {
                is_new_window = true;
            }
            "--open-project" => {
                if let Some(val) = args.get(idx + 1).filter(|v| !v.trim().is_empty()) {
                    project = Some(val.clone());
                }
                idx += 1;
            }
            "--open-session" => {
                if let Some(val) = args.get(idx + 1).filter(|v| !v.trim().is_empty()) {
                    session = Some(val.clone());
                }
                idx += 1;
            }
            _ => {}
        }
        idx += 1;
    }
    is_new_window.then_some(SecondaryWindowTarget { project, session })
}

pub fn is_secondary_window() -> bool {
    SECONDARY_WINDOW.get().copied().unwrap_or(false)
}

pub fn take_secondary_window_target() -> Option<SecondaryWindowTarget> {
    SECONDARY_TARGET.lock().ok().and_then(|mut slot| slot.take())
}

pub fn acquire_or_forward() -> io::Result<Option<InstanceGuard>> {
    let args: Vec<String> =
        std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned()).collect();
    if let Some(target) = parse_secondary_window_args(&args) {
        let _ = SECONDARY_WINDOW.set(true);
        if let Ok(mut slot) = SECONDARY_TARGET.lock() {
            *slot = Some(target);
        }
        return Ok(Some(InstanceGuard::secondary()));
    }
    let _ = SECONDARY_WINDOW.set(false);
    platform::acquire_or_forward(args)
}

pub fn poll() -> Vec<Vec<String>> {
    if is_secondary_window() {
        return Vec::new();
    }
    platform::poll()
}

pub fn receive_arguments(args: Vec<String>) -> io::Result<bool> {
    let (files, other): (Vec<_>, Vec<_>) =
        args.into_iter().partition(|arg| Path::new(arg).is_absolute());
    queue_open_files(files)?;
    #[cfg(target_os = "macos")]
    return crate::deep_links::receive_arguments(&other);
    #[cfg(not(target_os = "macos"))]
    Ok(!other.is_empty())
}

pub(crate) fn queue_open_files(files: Vec<String>) -> io::Result<()> {
    OPEN_FILES.lock().map_err(|_| io::Error::other("文件打开队列不可用"))?.extend(
        files.into_iter().filter(|path| Path::new(path).is_absolute()),
    );
    Ok(())
}

pub fn take_open_files() -> Vec<String> {
    OPEN_FILES.lock().map(|mut files| std::mem::take(&mut *files)).unwrap_or_default()
}

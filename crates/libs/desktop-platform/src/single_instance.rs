use std::io;
use std::path::Path;
use std::sync::Mutex;

#[cfg(unix)]
#[path = "single_instance_unix.rs"]
mod platform;
#[cfg(windows)]
#[path = "single_instance_windows.rs"]
mod platform;

pub use platform::InstanceGuard;

const MAX_REQUEST: usize = 16 * 1024;
static OPEN_FILES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static WINDOW_OPEN_REQUESTS: Mutex<Vec<SecondaryWindowTarget>> = Mutex::new(Vec::new());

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

fn extract_window_open_request(args: Vec<String>) -> (Option<SecondaryWindowTarget>, Vec<String>) {
    let mut is_new_window = false;
    let mut project = None;
    let mut session = None;
    let mut remaining = Vec::new();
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
            _ => remaining.push(args[idx].clone()),
        }
        idx += 1;
    }
    let request = (is_new_window || project.is_some() || session.is_some())
        .then_some(SecondaryWindowTarget { project, session });
    (request, remaining)
}

pub fn acquire_or_forward() -> io::Result<Option<InstanceGuard>> {
    let args: Vec<String> =
        std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned()).collect();
    platform::acquire_or_forward(args)
}

pub fn poll() -> Vec<Vec<String>> {
    platform::poll()
}

pub fn receive_arguments(args: Vec<String>) -> io::Result<bool> {
    let (window_request, remaining) = extract_window_open_request(args);
    if let Some(request) = window_request {
        queue_window_open_request(request)?;
    }
    let (files, other): (Vec<_>, Vec<_>) =
        remaining.into_iter().partition(|arg| Path::new(arg).is_absolute());
    queue_open_files(files)?;
    #[cfg(target_os = "macos")]
    return crate::deep_links::receive_arguments(&other);
    #[cfg(not(target_os = "macos"))]
    Ok(!other.is_empty())
}

pub fn queue_window_open_request(request: SecondaryWindowTarget) -> io::Result<()> {
    WINDOW_OPEN_REQUESTS
        .lock()
        .map_err(|_| io::Error::other("新窗口打开队列不可用"))?
        .push(request);
    Ok(())
}

pub fn take_window_open_requests() -> Vec<SecondaryWindowTarget> {
    WINDOW_OPEN_REQUESTS
        .lock()
        .map(|mut requests| std::mem::take(&mut *requests))
        .unwrap_or_default()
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

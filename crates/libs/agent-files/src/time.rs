use runtime_flags as flag;
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

#[cfg(test)]
#[path = "time_tests.rs"]
mod time_tests;

static READ: LazyLock<Mutex<HashMap<String, HashMap<String, SystemTime>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static LOCKS: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static LOCKS_SYNC: LazyLock<Mutex<HashMap<String, Arc<std::sync::Mutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn read(session_id: &str, file: &str) {
    let mut lock = READ.lock().unwrap_or_else(|e| e.into_inner());
    let session = lock.entry(session_id.to_string()).or_default();
    session.insert(file.to_string(), SystemTime::now());
}

pub fn get(session_id: &str, file: &str) -> Option<SystemTime> {
    READ.lock().ok().and_then(|m| m.get(session_id).and_then(|s| s.get(file)).copied())
}

pub async fn with_lock<T, F>(filepath: &str, f: F) -> T
where
    F: std::future::Future<Output = T>,
{
    let mutex = {
        let mut lock = LOCKS.lock().unwrap_or_else(|e| e.into_inner());
        lock.entry(filepath.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    };

    let guard = mutex.lock().await;
    let out = f.await;
    drop(guard);
    out
}

pub fn with_lock_sync<T>(filepath: &str, f: impl FnOnce() -> T) -> T {
    let mutex = {
        let mut lock = LOCKS_SYNC.lock().unwrap_or_else(|e| e.into_inner());
        lock.entry(filepath.to_string())
            .or_insert_with(|| Arc::new(std::sync::Mutex::new(())))
            .clone()
    };
    let guard = mutex.lock().unwrap_or_else(|e| e.into_inner());
    let out = f();
    drop(guard);
    out
}

#[derive(Debug)]
pub enum Error {
    MustReadFirst { filepath: String },
    ModifiedSinceRead { filepath: String },
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::MustReadFirst { filepath } => write!(
                f,
                "You must read file {} before overwriting it. Use the Read tool first",
                filepath
            ),
            Error::ModifiedSinceRead { filepath } => write!(
                f,
                "File {} has been modified since it was last read.\n\nPlease read the file again before modifying it.",
                filepath
            ),
            Error::Io(e) => write!(f, "{}", e),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Error::Io(value)
    }
}

pub async fn assert(session_id: &str, filepath: impl AsRef<Path>) -> Result<(), Error> {
    if *flag::VIBEWINDOW_DISABLE_FILETIME_CHECK {
        return Ok(());
    }

    let filepath = filepath.as_ref().to_path_buf();
    let filepath_str = filepath.to_string_lossy().to_string();
    let time = get(session_id, &filepath_str)
        .ok_or_else(|| Error::MustReadFirst { filepath: filepath_str.clone() })?;

    let stats = std::fs::metadata(&filepath)?;
    let mtime = stats.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    if mtime > time {
        return Err(Error::ModifiedSinceRead { filepath: filepath_str });
    }
    Ok(())
}

pub fn assert_sync(session_id: &str, filepath: impl AsRef<Path>) -> Result<(), Error> {
    if *flag::VIBEWINDOW_DISABLE_FILETIME_CHECK {
        return Ok(());
    }

    let filepath = filepath.as_ref().to_path_buf();
    let filepath_str = filepath.to_string_lossy().to_string();
    let time = get(session_id, &filepath_str)
        .ok_or_else(|| Error::MustReadFirst { filepath: filepath_str.clone() })?;

    let stats = std::fs::metadata(&filepath)?;
    let mtime = stats.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    if mtime > time {
        return Err(Error::ModifiedSinceRead { filepath: filepath_str });
    }
    Ok(())
}

pub fn normalize(path: impl AsRef<Path>) -> String {
    path.as_ref().to_string_lossy().into_owned()
}

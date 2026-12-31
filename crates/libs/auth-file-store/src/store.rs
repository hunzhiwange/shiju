use std::borrow::Cow;
use std::collections::HashMap;
use std::io::ErrorKind;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, RwLock};
#[cfg(not(unix))]
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use auth_types::Info;

const AUTH_CACHE_CAPACITY: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AuthFileStamp {
    Missing,
    NonFile,
    File {
        modified_ns: Option<i128>,
        len: u64,
        #[cfg(unix)]
        dev: u64,
        #[cfg(unix)]
        ino: u64,
        #[cfg(unix)]
        ctime_ns: i128,
    },
}

struct CachedAuthFile {
    stamp: AuthFileStamp,
    entries: Arc<HashMap<String, Info>>,
    last_used: AtomicU64,
}

static AUTH_FILE_CACHE: LazyLock<RwLock<HashMap<PathBuf, CachedAuthFile>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));
static AUTH_CACHE_TICK: AtomicU64 = AtomicU64::new(1);
static AUTH_REVISION: AtomicU64 = AtomicU64::new(1);

#[cfg(test)]
static DISK_READ_COUNT: AtomicU64 = AtomicU64::new(0);

pub fn auth_revision() -> u64 {
    AUTH_REVISION.load(Ordering::Acquire)
}

fn cache_key(path: &Path) -> Cow<'_, Path> {
    if path.is_absolute() {
        Cow::Borrowed(path)
    } else if let Ok(cwd) = std::env::current_dir() {
        Cow::Owned(cwd.join(path))
    } else {
        Cow::Borrowed(path)
    }
}

fn read_file_stamp(path: &Path) -> Option<AuthFileStamp> {
    match std::fs::metadata(path) {
        Ok(meta) if !meta.is_file() => Some(AuthFileStamp::NonFile),
        Ok(meta) => {
            #[cfg(unix)]
            {
                let modified_ns =
                    Some(i128::from(meta.mtime()) * 1_000_000_000 + i128::from(meta.mtime_nsec()));
                let ctime_ns =
                    i128::from(meta.ctime()) * 1_000_000_000 + i128::from(meta.ctime_nsec());
                Some(AuthFileStamp::File {
                    modified_ns,
                    len: meta.len(),
                    dev: meta.dev(),
                    ino: meta.ino(),
                    ctime_ns,
                })
            }
            #[cfg(not(unix))]
            {
                let modified_ns = meta.modified().ok().map(system_time_nanos);
                Some(AuthFileStamp::File { modified_ns, len: meta.len() })
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Some(AuthFileStamp::Missing),
        Err(_) => None,
    }
}

#[cfg(not(unix))]
fn system_time_nanos(time: SystemTime) -> i128 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_nanos() as i128,
        Err(err) => -(err.duration().as_nanos() as i128),
    }
}

fn read_auth_file_uncached(path: &Path) -> HashMap<String, Info> {
    #[cfg(test)]
    DISK_READ_COUNT.fetch_add(1, Ordering::Relaxed);

    let Ok(content) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };

    let Ok(value) = serde_json::from_str::<Value>(&content) else {
        return HashMap::new();
    };

    let Some(obj) = value.as_object() else {
        return HashMap::new();
    };

    let mut out = HashMap::with_capacity(obj.len());
    for (k, v) in obj {
        if let Ok(info) = serde_json::from_value::<Info>(v.clone()) {
            out.insert(k.clone(), info);
        }
    }
    out
}

pub fn invalidate_cache(path: &Path) {
    let key = cache_key(path);
    let mut guard = AUTH_FILE_CACHE.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.remove(key.as_ref());
    AUTH_REVISION.fetch_add(1, Ordering::AcqRel);
}

pub fn resolve_filepath(home: &Path, data: &Path) -> PathBuf {
    let legacy = config_runtime_paths::home_config_dir(home).join("auth.json");
    if legacy.exists() {
        return legacy;
    }

    let primary = data.join("auth.json");
    if primary.exists() {
        return primary;
    }

    legacy
}

pub fn all_from_arc(path: &Path) -> Arc<HashMap<String, Info>> {
    let Some(stamp) = read_file_stamp(path) else {
        return Arc::new(HashMap::new());
    };
    let key = cache_key(path);

    {
        let guard = AUTH_FILE_CACHE.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(cached) = guard.get(key.as_ref())
            && cached.stamp == stamp
        {
            cached
                .last_used
                .store(AUTH_CACHE_TICK.fetch_add(1, Ordering::Relaxed), Ordering::Relaxed);
            return Arc::clone(&cached.entries);
        }
    }

    let entries = match stamp {
        AuthFileStamp::Missing | AuthFileStamp::NonFile => Arc::new(HashMap::new()),
        AuthFileStamp::File { .. } => Arc::new(read_auth_file_uncached(path)),
    };

    let mut guard = AUTH_FILE_CACHE.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !guard.contains_key(key.as_ref()) && guard.len() >= AUTH_CACHE_CAPACITY {
        if let Some(oldest) = guard
            .iter()
            .min_by_key(|(_, entry)| entry.last_used.load(Ordering::Relaxed))
            .map(|(k, _)| k.clone())
        {
            guard.remove(&oldest);
        }
    }
    let tick = AUTH_CACHE_TICK.fetch_add(1, Ordering::Relaxed);
    guard.insert(
        key.into_owned(),
        CachedAuthFile { stamp, entries: Arc::clone(&entries), last_used: AtomicU64::new(tick) },
    );
    entries
}

pub fn all_from(path: &Path) -> HashMap<String, Info> {
    all_from_arc(path).as_ref().clone()
}

pub fn get_from(path: &Path, provider_id: &str) -> Option<Info> {
    all_from_arc(path).get(provider_id).cloned()
}

pub fn set_to(path: &Path, key: &str, info: &Info) -> Result<(), std::io::Error> {
    let mut data = read_auth_file_uncached(path);
    data.insert(key.to_string(), info.clone());
    let result = write_auth_file(path, &data);
    invalidate_cache(path);
    result
}

pub fn remove_from(path: &Path, key: &str) -> Result<(), std::io::Error> {
    let mut data = read_auth_file_uncached(path);
    data.remove(key);
    let result = write_auth_file(path, &data);
    invalidate_cache(path);
    result
}

fn write_auth_file(path: &Path, data: &HashMap<String, Info>) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let content = serde_json::to_string_pretty(data).map_err(std::io::Error::other)?;
    std::fs::write(path, content)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }

    Ok(())
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod store_tests;

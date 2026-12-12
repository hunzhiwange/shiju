use agent_bus as bus;
use crate::ignore;
use runtime_flags as flag;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

#[cfg(test)]
#[path = "watcher_tests.rs"]
mod watcher_tests;

pub mod event {
    use agent_bus as bus;

    pub const UPDATED: bus::Definition = bus::Definition { r#type: "file.watcher.updated" };
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdatedProperties {
    pub file: String,
    pub event: String,
}

#[cfg(not(target_arch = "wasm32"))]
static TASKS: LazyLock<Mutex<HashMap<String, tokio::task::JoinHandle<()>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[cfg(not(target_arch = "wasm32"))]
fn scan_snapshot(root: &Path) -> HashMap<String, SystemTime> {
    let mut out = HashMap::new();

    let walker = walkdir::WalkDir::new(root).follow_links(false);

    for entry in walker.into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_dir() {
            let name = entry.file_name().to_string_lossy();
            if name == ".git" {
                continue;
            }
        }

        if !entry.file_type().is_file() {
            continue;
        }

        let path = entry.path();

        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .to_string()
            .replace('\\', "/");

        if rel.starts_with(".git/") {
            continue;
        }

        if ignore::matches(&rel, None, None) {
            continue;
        }

        if let Ok(meta) = path.metadata() {
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            out.insert(rel, mtime);
        }
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
fn snapshot_updates(
    previous: &HashMap<String, SystemTime>,
    next: &HashMap<String, SystemTime>,
) -> Vec<UpdatedProperties> {
    let mut updates = Vec::new();

    for (path, mtime) in next {
        match previous.get(path) {
            None => {
                updates.push(UpdatedProperties { file: path.clone(), event: "add".to_string() })
            }
            Some(old) if old != mtime => {
                updates.push(UpdatedProperties { file: path.clone(), event: "change".to_string() })
            }
            Some(_) => {}
        }
    }

    for path in previous.keys() {
        if !next.contains_key(path) {
            updates.push(UpdatedProperties { file: path.clone(), event: "unlink".to_string() });
        }
    }

    updates
}

#[cfg(not(target_arch = "wasm32"))]
pub fn init(directory: impl AsRef<Path>) {
    if *flag::VIBEWINDOW_EXPERIMENTAL_DISABLE_FILEWATCHER {
        return;
    }

    if !*flag::VIBEWINDOW_EXPERIMENTAL_FILEWATCHER {
        return;
    }

    let dir = directory.as_ref().to_path_buf();
    let key = dir.to_string_lossy().to_string();

    let mut tasks = TASKS.lock().unwrap_or_else(|e| e.into_inner());

    if tasks.contains_key(&key) {
        return;
    }

    let handle = tokio::spawn(async move {
        let mut prev = scan_snapshot(&dir);

        loop {
            tokio::time::sleep(Duration::from_millis(750)).await;

            let next = scan_snapshot(&dir);

            for update in snapshot_updates(&prev, &next) {
                let _ = bus::publish(event::UPDATED, update, None);
            }

            prev = next;
        }
    });

    tasks.insert(key, handle);
}

#[cfg(target_arch = "wasm32")]
pub fn init(_directory: impl AsRef<Path>) {}

#[cfg(not(target_arch = "wasm32"))]
pub fn stop(directory: impl AsRef<Path>) {
    let dir = directory.as_ref().to_path_buf();
    let key = dir.to_string_lossy().to_string();

    let mut tasks = TASKS.lock().unwrap_or_else(|e| e.into_inner());

    if let Some(handle) = tasks.remove(&key) {
        handle.abort();
    }
}

#[cfg(target_arch = "wasm32")]
pub fn stop(_directory: impl AsRef<Path>) {}

#[cfg(not(target_arch = "wasm32"))]
pub fn running(directory: impl AsRef<Path>) -> bool {
    let dir = directory.as_ref().to_path_buf();
    let key = dir.to_string_lossy().to_string();

    TASKS.lock().ok().is_some_and(|m| m.contains_key(&key))
}

#[cfg(target_arch = "wasm32")]
pub fn running(_directory: impl AsRef<Path>) -> bool {
    false
}

pub fn publish_updated(file: impl Into<String>, event: impl Into<String>) {
    let mut props = Map::new();
    props.insert("file".to_string(), Value::String(file.into()));
    props.insert("event".to_string(), Value::String(event.into()));
    bus::publish_value(event::UPDATED, Value::Object(props), None);
}

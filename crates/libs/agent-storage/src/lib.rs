use agent_async::lock;
use agent_log as log;
use agent_paths as global;
#[cfg(not(target_arch = "wasm32"))]
use git2::Repository;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::OnceCell;
#[cfg(not(target_arch = "wasm32"))]
use walkdir::WalkDir;

pub use storage_types::{Error, NotFoundError};

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
struct StorageState {
    dir: PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
static STATE: LazyLock<OnceCell<StorageState>> = LazyLock::new(OnceCell::new);

static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    let mut tags = Map::new();
    tags.insert("service".to_string(), Value::String("storage".to_string()));
    log::create(Some(tags))
});

#[cfg(not(target_arch = "wasm32"))]
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

#[cfg(not(target_arch = "wasm32"))]
async fn state() -> &'static StorageState {
    STATE
        .get_or_init(|| async {
            let dir = storage_root_dir();
            let _ = tokio::fs::create_dir_all(&dir).await;

            let migration_path = dir.join("migration");
            let migration = tokio::fs::read_to_string(&migration_path)
                .await
                .ok()
                .and_then(|s| s.trim().parse::<usize>().ok())
                .unwrap_or(0);

            let migrations_len = 1usize;
            for index in migration..migrations_len {
                LOGGER.info("running migration".to_string(), {
                    let mut extra = Map::new();
                    extra.insert("index".to_string(), Value::Number(index.into()));
                    Some(extra)
                });
                let result = match index {
                    0 => migration_0(dir.clone()).await,
                    _ => Ok(()),
                };
                if let Err(e) = result {
                    LOGGER.error("failed to run migration", {
                        let mut extra = Map::new();
                        extra.insert("index".to_string(), Value::Number(index.into()));
                        extra.insert("error".to_string(), Value::String(e.to_string()));
                        Some(extra)
                    });
                }
                let _ = tokio::fs::write(&migration_path, (index + 1).to_string()).await;
            }

            StorageState { dir }
        })
        .await
}

#[cfg(not(target_arch = "wasm32"))]
fn storage_root_dir() -> PathBuf {
    storage_root_dir_for_home(&global::paths().home)
}

#[cfg(not(target_arch = "wasm32"))]
fn storage_root_dir_for_home(home: &Path) -> PathBuf {
    config_runtime_paths::home_config_dir(home).join("storage")
}

#[cfg(not(target_arch = "wasm32"))]
fn target_path(dir: &Path, key: &[&str]) -> PathBuf {
    let mut p = dir.to_path_buf();
    for k in key {
        p.push(k);
    }
    p.set_extension("json");
    p
}

#[cfg(not(target_arch = "wasm32"))]
fn not_found_for(path: &Path) -> Error {
    Error::NotFound(NotFoundError { message: format!("Resource not found: {}", path.display()) })
}

#[cfg(not(target_arch = "wasm32"))]
fn map_io_error(e: std::io::Error, path: &Path) -> Error {
    if e.kind() == std::io::ErrorKind::NotFound {
        return not_found_for(path);
    }
    Error::Io(e)
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn remove(key: &[&str]) -> Result<(), Error> {
    let dir = state().await.dir.clone();
    let target = target_path(&dir, key);
    let lock_key = target.to_string_lossy().to_string();
    let _guard = lock::write(&lock_key).await;
    match tokio::fs::remove_file(&target).await {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(map_io_error(e, &target)),
    }
}

#[cfg(target_arch = "wasm32")]
pub async fn remove(_key: &[&str]) -> Result<(), Error> {
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn read<T: DeserializeOwned>(key: &[&str]) -> Result<T, Error> {
    let dir = state().await.dir.clone();
    let target = target_path(&dir, key);
    let lock_key = target.to_string_lossy().to_string();
    let _guard = lock::read(&lock_key).await;
    let content = tokio::fs::read(&target).await.map_err(|e| map_io_error(e, &target))?;
    Ok(serde_json::from_slice::<T>(&content)?)
}

#[cfg(target_arch = "wasm32")]
pub async fn read<T: DeserializeOwned>(_key: &[&str]) -> Result<T, Error> {
    Err(Error::NotFound(NotFoundError { message: "Not supported on WASM".to_string() }))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn write<T: Serialize>(key: &[&str], content: &T) -> Result<(), Error> {
    let dir = state().await.dir.clone();
    let target = target_path(&dir, key);
    let lock_key = target.to_string_lossy().to_string();
    let _guard = lock::write(&lock_key).await;
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let out = serde_json::to_vec(content)?;
    tokio::fs::write(&target, out).await.map_err(|e| map_io_error(e, &target))?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn atomic_reader<T: DeserializeOwned>(
    key: &[&str],
) -> impl Fn() -> Result<T, Error> + use<T> {
    let target = target_path(&state().await.dir, key);
    move || {
        let bytes = std::fs::read(&target).map_err(|error| map_io_error(error, &target))?;
        Ok(serde_json::from_slice(&bytes)?)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn write_atomic<T: Serialize>(key: &[&str], content: &T) -> Result<(), Error> {
    let dir = state().await.dir.clone();
    let target = target_path(&dir, key);
    let _guard = lock::write(&target.to_string_lossy()).await;
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let temporary = target.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let bytes = serde_json::to_vec(content)?;
    let result = async {
        tokio::fs::write(&temporary, bytes).await?;
        tokio::fs::rename(&temporary, &target).await
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&temporary).await;
    }
    result.map_err(Error::from)
}

#[cfg(target_arch = "wasm32")]
pub async fn write_atomic<T: Serialize>(_key: &[&str], _content: &T) -> Result<(), Error> {
    Err(Error::NotFound(NotFoundError { message: "Not supported on WASM".into() }))
}

#[cfg(target_arch = "wasm32")]
pub async fn write<T: Serialize>(_key: &[&str], _content: &T) -> Result<(), Error> {
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn update<T: DeserializeOwned + Serialize>(
    key: &[&str],
    f: impl FnOnce(&mut T),
) -> Result<T, Error> {
    let dir = state().await.dir.clone();
    let target = target_path(&dir, key);
    let lock_key = target.to_string_lossy().to_string();
    let _guard = lock::write(&lock_key).await;
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let content = tokio::fs::read(&target).await.map_err(|e| map_io_error(e, &target))?;
    let mut value = serde_json::from_slice::<T>(&content)?;
    f(&mut value);
    let out = serde_json::to_vec(&value)?;
    tokio::fs::write(&target, out).await.map_err(|e| map_io_error(e, &target))?;
    Ok(value)
}

#[cfg(target_arch = "wasm32")]
pub async fn update<T: DeserializeOwned + Serialize>(
    _key: &[&str],
    _f: impl FnOnce(&mut T),
) -> Result<T, Error> {
    Err(Error::NotFound(NotFoundError { message: "Not supported on WASM".to_string() }))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn list(prefix: &[&str]) -> Result<Vec<Vec<String>>, Error> {
    list_impl(prefix, false).await
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn list_strict(prefix: &[&str]) -> Result<Vec<Vec<String>>, Error> {
    list_impl(prefix, true).await
}

#[cfg(not(target_arch = "wasm32"))]
fn collect_json_keys_in_dir(
    dir: &Path,
    prefix: &mut Vec<String>,
    strict: bool,
    out: &mut Vec<Vec<String>>,
) -> Result<(), Error> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if strict => return Err(Error::Io(error)),
        Err(_) => return Ok(()),
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) if strict => return Err(Error::Io(error)),
            Err(_) => continue,
        };
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(error) if strict => return Err(Error::Io(error)),
            Err(_) => continue,
        };
        if file_type.is_file() {
            let file_name = entry.file_name();
            let file_name = file_name.to_string_lossy();
            let Some(stem) = file_name.strip_suffix(".json") else {
                continue;
            };
            let mut parts = Vec::with_capacity(prefix.len() + 1);
            parts.extend(prefix.iter().cloned());
            parts.push(stem.to_owned());
            out.push(parts);
        } else if file_type.is_dir() {
            let dir_name = entry.file_name().to_string_lossy().into_owned();
            prefix.push(dir_name);
            let result = collect_json_keys_in_dir(&entry.path(), prefix, strict, out);
            prefix.pop();
            result?;
        }
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
async fn list_impl(prefix: &[&str], strict: bool) -> Result<Vec<Vec<String>>, Error> {
    let dir = state().await.dir.clone();
    let mut base = dir.clone();
    for p in prefix {
        base.push(p);
    }
    let mut prefix_vec: Vec<String> = prefix.iter().map(|s| s.to_string()).collect();

    tokio::task::spawn_blocking(move || {
        if strict {
            match std::fs::metadata(&base) {
                Ok(metadata) if metadata.is_dir() => {}
                Ok(_) => {
                    return Err(Error::Io(std::io::Error::other(
                        "storage prefix is not a directory",
                    )));
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
                Err(error) => return Err(Error::Io(error)),
            }
        }
        if !base.is_dir() {
            return Ok(Vec::<Vec<String>>::new());
        }
        let mut out: Vec<Vec<String>> = Vec::new();
        collect_json_keys_in_dir(&base, &mut prefix_vec, strict, &mut out)?;
        out.sort();
        Ok(out)
    })
    .await?
}

#[cfg(target_arch = "wasm32")]
pub async fn list_strict(_prefix: &[&str]) -> Result<Vec<Vec<String>>, Error> {
    Err(Error::Io(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "strict storage enumeration requires native storage",
    )))
}

#[cfg(target_arch = "wasm32")]
pub async fn list(_prefix: &[&str]) -> Result<Vec<Vec<String>>, Error> {
    Ok(Vec::new())
}

#[cfg(not(target_arch = "wasm32"))]
async fn migration_0(storage_dir: PathBuf) -> Result<(), Error> {
    tokio::task::spawn_blocking(move || migration_0_blocking(&storage_dir)).await?
}

#[cfg(not(target_arch = "wasm32"))]
fn migration_0_blocking(storage_dir: &Path) -> Result<(), Error> {
    let project_dir = global::paths().data.join("project");
    if !project_dir.is_dir() {
        return Ok(());
    }

    let Ok(entries) = std::fs::read_dir(&project_dir) else { return Ok(()) };
    for entry in entries.flatten() {
        let full_project_dir = entry.path();
        if !full_project_dir.is_dir() {
            continue;
        }
        let Some(project_name) =
            full_project_dir.file_name().and_then(|s| s.to_str()).map(|s| s.to_string())
        else {
            continue;
        };

        LOGGER.info(format!("migrating project {}", project_name), None);

        let mut project_id = project_name.clone();

        if project_id != "global" {
            let message_root = full_project_dir.join("storage").join("session").join("message");
            if !message_root.is_dir() {
                continue;
            }

            let mut found_root: Option<String> = None;
            for e in WalkDir::new(&message_root).max_depth(3).into_iter().flatten() {
                if !e.file_type().is_file() {
                    continue;
                }
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) != Some("json") {
                    continue;
                }
                if let Ok(s) = std::fs::read_to_string(p)
                    && let Ok(v) = serde_json::from_str::<Value>(&s)
                    && let Some(root) =
                        v.get("path").and_then(|x| x.get("root")).and_then(|x| x.as_str())
                {
                    found_root = Some(root.to_string());
                    break;
                }
            }
            let Some(worktree) = found_root else {
                continue;
            };

            if !Path::new(&worktree).is_dir() {
                continue;
            }

            let Ok(repo) = Repository::discover(&worktree) else { continue };
            let Some(id) = root_commit_id(&repo) else { continue };
            project_id = id.clone();

            let project_out_dir = storage_dir.join("project");
            let _ = std::fs::create_dir_all(&project_out_dir);
            let project_out = project_out_dir.join(format!("{}.json", project_id));
            let now = now_ms();
            let mut obj = Map::new();
            obj.insert("id".to_string(), Value::String(id));
            obj.insert("vcs".to_string(), Value::String("git".to_string()));
            obj.insert("worktree".to_string(), Value::String(worktree.clone()));
            let mut time = Map::new();
            time.insert("created".to_string(), Value::Number(now.into()));
            time.insert("initialized".to_string(), Value::Number(now.into()));
            obj.insert("time".to_string(), Value::Object(time));
            let _ = std::fs::write(
                &project_out,
                serde_json::to_string(&Value::Object(obj)).unwrap_or_default(),
            );

            LOGGER.info(format!("migrating session content for project {}", project_id), None);

            let session_message_root =
                full_project_dir.join("storage").join("session").join("message");
            let Ok(session_entries) = std::fs::read_dir(&session_message_root) else { continue };
            for session_entry in session_entries.flatten() {
                let msg_dir = session_entry.path();
                if !msg_dir.is_dir() {
                    continue;
                }
                let Some(session_id) =
                    msg_dir.file_name().and_then(|s| s.to_str()).map(|s| s.to_string())
                else {
                    continue;
                };
                LOGGER.info(format!("migrating messages for session {}", session_id), None);

                let Ok(msg_entries) = std::fs::read_dir(&msg_dir) else { continue };
                for msg_entry in msg_entries.flatten() {
                    let msg_file = msg_entry.path();
                    if msg_file.extension().and_then(|s| s.to_str()) != Some("json") {
                        continue;
                    }
                    let Some(msg_basename) =
                        msg_file.file_name().and_then(|s| s.to_str()).map(|s| s.to_string())
                    else {
                        continue;
                    };
                    let dest = storage_dir.join("message").join(&session_id).join(&msg_basename);
                    if let Some(parent) = dest.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let Ok(msg_content) = std::fs::read_to_string(&msg_file) else { continue };
                    let Ok(msg_json) = serde_json::from_str::<Value>(&msg_content) else {
                        continue;
                    };
                    let _ =
                        std::fs::write(&dest, serde_json::to_string(&msg_json).unwrap_or_default());

                    let Some(message_id) =
                        msg_json.get("id").and_then(|x| x.as_str()).map(|s| s.to_string())
                    else {
                        continue;
                    };
                    LOGGER.info(format!("migrating parts for message {}", message_id), None);

                    let part_dir = full_project_dir
                        .join("storage")
                        .join("session")
                        .join("part")
                        .join(&session_id)
                        .join(&message_id);
                    let Ok(part_entries) = std::fs::read_dir(&part_dir) else { continue };
                    for part_entry in part_entries.flatten() {
                        let part_file = part_entry.path();
                        if part_file.extension().and_then(|s| s.to_str()) != Some("json") {
                            continue;
                        }
                        let Some(part_basename) =
                            part_file.file_name().and_then(|s| s.to_str()).map(|s| s.to_string())
                        else {
                            continue;
                        };
                        let dest = storage_dir.join("part").join(&message_id).join(&part_basename);
                        if let Some(parent) = dest.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        let Ok(part_content) = std::fs::read_to_string(&part_file) else {
                            continue;
                        };
                        let Ok(part_json) = serde_json::from_str::<Value>(&part_content) else {
                            continue;
                        };
                        let _ = std::fs::write(
                            &dest,
                            serde_json::to_string(&part_json).unwrap_or_default(),
                        );
                    }
                }
            }
        }
    }

    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn root_commit_id(repo: &Repository) -> Option<String> {
    let mut revwalk = repo.revwalk().ok()?;
    let Ok(refs) = repo.references() else { return None };
    for r in refs {
        let Ok(r) = r else { continue };
        let Some(oid) = r.target() else { continue };
        let _ = revwalk.push(oid);
    }

    let mut roots: Vec<String> = Vec::new();
    for oid in revwalk.flatten() {
        let Ok(commit) = repo.find_commit(oid) else { continue };
        if commit.parent_count() == 0 {
            roots.push(commit.id().to_string());
        }
    }
    roots.sort();
    roots.into_iter().next()
}
#[cfg(test)]
mod tests;

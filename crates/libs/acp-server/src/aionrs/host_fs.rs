//! Native Write/Edit reach the current ACP client's Host FS; the child stays read-only.
use super::{linux::map_path, process::failure};
use crate::server::{BackendError, BackendHostWrite};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::{mpsc, oneshot};

pub(super) const MOUNT: usize = 16;

#[derive(Clone)]
pub(super) struct Context {
    pub workspace: PathBuf,
    pub write_root: PathBuf,
    pub snapshot: PathBuf,
    pub requests: mpsc::UnboundedSender<BackendHostWrite>,
    pub poisoned: Arc<AtomicBool>,
    pub read_files: Arc<std::sync::Mutex<std::collections::HashSet<PathBuf>>>,
}

struct WriteAttempt {
    poisoned: Arc<AtomicBool>,
    resolved: bool,
}
impl Drop for WriteAttempt {
    fn drop(&mut self) {
        // A disconnected callback may have committed already. Never reuse an
        // uncertain view or report cancellation as proof that no host write occurred.
        if !self.resolved {
            self.poisoned.store(true, Ordering::SeqCst);
        }
    }
}

impl Context {
    pub async fn execute(&self, name: &str, arguments: &Value) -> Result<Value, BackendError> {
        if self.poisoned.load(Ordering::SeqCst) {
            return Err(failure("retired filesystem view"));
        }
        let path = arguments
            .get("file_path")
            .and_then(Value::as_str)
            .ok_or_else(|| failure("missing write path"))?;
        let relative = relative_path(path).ok_or_else(|| failure("invalid write path"))?;
        let host = self.workspace.join(&relative);
        if !host.starts_with(&self.write_root) {
            return Err(failure("write outside current scope"));
        }
        let staged = self.snapshot.join(&relative);
        if name == "Edit" && !self.read_files.lock().unwrap().contains(&relative) {
            return Err(failure("Edit requires a successful Read in this session"));
        }
        let content = proposed_content(name, arguments, &staged)?;
        // In particular, a stale Edit must never replace a concurrently changed host file.
        let baseline = read_file(&self.snapshot, &relative)?;
        if read_file(&self.workspace, &relative)? != baseline {
            return Err(failure("workspace changed since the snapshot"));
        }
        let (response, answer) = oneshot::channel();
        self.requests
            .send(BackendHostWrite { path: host, content: content.clone(), response })
            .map_err(|_| failure("no active host filesystem"))?;
        let mut attempt = WriteAttempt { poisoned: self.poisoned.clone(), resolved: false };
        match answer.await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                attempt.resolved = true;
                return Err(error);
            }
            Err(_) => return Err(failure("host outcome unknown; session must restart")),
        }
        if refresh(&self.snapshot, &relative, &content).is_err() {
            self.poisoned.store(true, Ordering::SeqCst);
            return Ok(
                json!({"isError":true,"content":"Host write committed; snapshot refresh failed. Restart this session before continuing."}),
            );
        }
        attempt.resolved = true;
        self.read_files.lock().unwrap().insert(relative);
        Ok(
            json!({"isError":false,"content":"Workspace file updated through the current Host FS policy"}),
        )
    }
}

pub(super) fn relative_path(path: &str) -> Option<PathBuf> {
    let path = map_path(Path::new(path), Path::new("/tmp/work"), Path::new("/"))?;
    let relative = path.strip_prefix("/").ok()?.to_path_buf();
    if relative.as_os_str().is_empty()
        || relative.components().any(|part| match part {
            Component::Normal(name) => name.to_str().is_none_or(|name| name.starts_with('.')),
            _ => true,
        })
    {
        return None;
    }
    Some(relative)
}

fn proposed_content(name: &str, args: &Value, staged: &Path) -> Result<String, BackendError> {
    let text = |key| {
        args.get(key).and_then(Value::as_str).ok_or_else(|| failure("invalid write arguments"))
    };
    let content = match name {
        "Write" => text("content")?.to_owned(),
        "Edit" => {
            let old = text("old_string")?;
            let new = text("new_string")?;
            if old.is_empty() {
                return Err(failure("empty edit match"));
            }
            let original = fs::read_to_string(staged).map_err(failure)?;
            let all = args.get("replace_all").and_then(Value::as_bool).unwrap_or(false);
            apply_edit(&original, old, new, all)?
        }
        _ => return Err(failure("unsupported host operation")),
    };
    if content.len() > 1024 * 1024 {
        return Err(failure("oversized write"));
    }
    Ok(content)
}

fn apply_edit(original: &str, old: &str, new: &str, all: bool) -> Result<String, BackendError> {
    if old.is_empty() {
        return Err(failure("empty edit match"));
    }
    let lf = old.replace("\r\n", "\n");
    let mut candidates = vec![old.to_owned(), lf.clone(), lf.replace('\n', "\r\n")];
    candidates.sort();
    candidates.dedup();
    let matches =
        candidates.iter().filter(|pattern| original.contains(pattern.as_str())).collect::<Vec<_>>();
    if matches.len() != 1 {
        return Err(failure("missing or ambiguous edit line endings"));
    }
    let pattern = matches[0];
    if !all && original.matches(pattern.as_str()).count() != 1 {
        return Err(failure("ambiguous edit"));
    }
    let crlf = pattern.contains("\r\n") || (!pattern.contains('\n') && original.contains("\r\n"));
    let new = new.replace("\r\n", "\n");
    let new = if crlf { new.replace('\n', "\r\n") } else { new };
    Ok(if all {
        original.replace(pattern.as_str(), &new)
    } else {
        original.replacen(pattern.as_str(), &new, 1)
    })
}

fn read_file(root: &Path, relative: &Path) -> Result<Option<Vec<u8>>, BackendError> {
    use std::os::fd::AsRawFd;
    let parent = root.join(relative.parent().ok_or_else(|| failure("invalid parent"))?);
    let directory = match super::linux::open_source_directory(&parent) {
        Ok(directory) => directory,
        Err(_) if !parent.exists() => return Ok(None),
        Err(error) => return Err(error),
    };
    let path = PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd()))
        .join(relative.file_name().unwrap());
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failure(error)),
    };
    let metadata = file.metadata().map_err(failure)?;
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(failure("invalid workspace file"));
    }
    let mut bytes = Vec::new();
    file.take(1024 * 1024 + 1).read_to_end(&mut bytes).map_err(failure)?;
    if bytes.len() > 1024 * 1024 {
        return Err(failure("oversized baseline"));
    }
    Ok(Some(bytes))
}

fn refresh(root: &Path, relative: &Path, content: &str) -> Result<(), BackendError> {
    // Only the trusted broker mutates this private tree; the child mounts it read-only.
    let path = root.join(relative);
    fs::create_dir_all(path.parent().ok_or_else(|| failure("missing parent"))?).map_err(failure)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(failure)?;
    let metadata = file.metadata().map_err(failure)?;
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(failure("invalid snapshot file"));
    }
    file.set_len(0).map_err(failure)?;
    file.write_all(content.as_bytes()).map_err(failure)
}

#[cfg(test)]
#[path = "host_fs_tests.rs"]
mod tests;

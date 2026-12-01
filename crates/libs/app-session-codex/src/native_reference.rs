//! Exact native Codex history lookup for a workbench launch.
use std::{
    ffi::CString,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
        },
    },
    path::{Component, Path, PathBuf},
};

use serde_json::Value;
use uuid::Uuid;

use crate::rollout;

const MAX_METADATA_BYTES: usize = 256 * 1024;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid Codex root session history")
}

fn matches_id(path: &Path, id: Uuid) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else { return false };
    let plain = rollout::logical_file_name(name);
    plain.starts_with("rollout-") && plain.ends_with(&format!("-{id}.jsonl"))
}

/// Open the reported rollout through directory descriptors so intermediate symlink
/// replacements cannot redirect the read. Only the first native metadata row is read.
pub fn verify(root: &Path, path: &Path, id: Uuid, cwd: &Path) -> io::Result<()> {
    if id.is_nil() || !matches_id(path, id) || !rollout::is_rollout_file(path) {
        return Err(invalid());
    }
    let relative = path.strip_prefix(root).map_err(|_| invalid())?;
    if !relative.starts_with("sessions") || root.canonicalize()? != root {
        return Err(invalid());
    }
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open("/")?;
    let mut components = path.components().peekable();
    if components.next() != Some(Component::RootDir) {
        return Err(invalid());
    }
    while let Some(component) = components.next() {
        let Component::Normal(name) = component else { return Err(invalid()) };
        let name = CString::new(name.as_bytes())?;
        let directory = if components.peek().is_some() { libc::O_DIRECTORY } else { 0 };
        // The descriptor stays open until openat has resolved its immediate child.
        let fd = unsafe {
            libc::openat(
                file.as_raw_fd(),
                name.as_ptr(),
                directory | libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // openat returned a new, owned descriptor.
        file = unsafe { File::from_raw_fd(fd) };
    }
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(invalid());
    }
    let mut line = Vec::new();
    rollout::reader_from_file(path, file)?
        .take(MAX_METADATA_BYTES as u64)
        .read_until(b'\n', &mut line)?;
    if line.last() != Some(&b'\n') {
        return Err(invalid());
    }
    let value: Value = serde_json::from_slice(&line)?;
    let meta = &value["payload"];
    if value["type"] != "session_meta"
        || meta["id"].as_str().and_then(|value| value.parse().ok()) != Some(id)
        || !meta["parent_thread_id"].is_null()
        || meta["attached_thread"] == true
        || (!meta["session_id"].is_null()
            && meta["session_id"].as_str().and_then(|value| value.parse().ok()) != Some(id))
        || !matches!(meta["source"].as_str(), Some("cli" | "vscode"))
        || meta["thread_source"].as_str().is_some_and(|source| source != "user")
        || !meta["cwd"].as_str().is_some_and(|path| {
            let path = Path::new(path);
            path.is_absolute() && path.canonicalize().is_ok_and(|actual| actual == cwd)
        })
    {
        return Err(invalid());
    }
    Ok(())
}

/// Resolve only a known UUID. Refuse ambiguity across different logical rollouts.
pub fn find(root: &Path, id: Uuid, cwd: &Path) -> io::Result<PathBuf> {
    if id.is_nil() || root.canonicalize()? != root {
        return Err(invalid());
    }
    let mut directories = vec![(root.join("sessions"), 0)];
    let mut candidates = Vec::new();
    let mut visited = 0;
    while let Some((directory, depth)) = directories.pop() {
        if depth > 32 || !fs::symlink_metadata(&directory)?.is_dir() {
            return Err(invalid());
        }
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            visited += 1;
            if visited > 100_000 {
                return Err(invalid());
            }
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_dir() {
                directories.push((path, depth + 1));
            } else if matches_id(&path, id) {
                candidates.push(path);
            }
        }
    }
    let mut candidates = rollout::dedupe_siblings(candidates).into_iter();
    let path = candidates.next().ok_or(io::ErrorKind::NotFound)?;
    if candidates.next().is_some() {
        return Err(invalid());
    }
    verify(root, &path, id, cwd)?;
    Ok(path)
}

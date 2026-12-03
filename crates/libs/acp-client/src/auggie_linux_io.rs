//! Request-owned read-only workspace snapshots and private Auggie history.
//!
//! The caller selects the currently authorized workspace and derives the history
//! root from its session reference. This module never writes workspace data back.

use std::{
    ffi::{CString, OsStr},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
        },
    },
    path::{Component, Path, PathBuf},
};

const BYTE_LIMIT: u64 = 64 * 1024 * 1024;
const ENTRY_LIMIT: usize = 4096;
const DEPTH_LIMIT: usize = 64;

/// A callback owned until the real child has been reaped. The callback cannot
/// turn a kill request, timeout, or dropped Tokio future into an exit receipt.
pub(crate) trait ProcessLease: Send {
    fn started(&mut self) {}
    fn reaped(&mut self) {}
}

impl ProcessLease for File {}

fn denied(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn name(value: &OsStr) -> io::Result<CString> {
    if value.as_bytes().is_empty()
        || matches!(value.as_bytes(), b"." | b"..")
        || value.as_bytes().contains(&b'/')
    {
        return Err(invalid("invalid Auggie snapshot entry name"));
    }
    CString::new(value.as_bytes()).map_err(|_| invalid("invalid Auggie snapshot entry name"))
}

fn child(directory: &File, entry: &OsStr, flags: i32, mode: libc::mode_t) -> io::Result<File> {
    let entry = name(entry)?;
    let descriptor = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            entry.as_ptr(),
            flags | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK,
            mode,
        )
    };
    if descriptor < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { File::from_raw_fd(descriptor) })
}

fn open_directory(path: &Path) -> io::Result<File> {
    if !path.is_absolute() {
        return Err(invalid("Auggie snapshot root must be absolute"));
    }
    let mut directory = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open("/")?;
    for component in path.components().skip(1) {
        let Component::Normal(entry) = component else {
            return Err(invalid("invalid Auggie snapshot root"));
        };
        directory = child(&directory, entry, libc::O_RDONLY | libc::O_DIRECTORY, 0)?;
    }
    Ok(directory)
}

fn fd_path(file: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

fn private_directory(directory: &File) -> io::Result<()> {
    let metadata = directory.metadata()?;
    if !metadata.is_dir()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o7777 != 0o700
    {
        return Err(denied("Auggie history/stage directory must be private and owned"));
    }
    Ok(())
}

fn same_identity(left: &fs::Metadata, right: &fs::Metadata) -> bool {
    left.dev() == right.dev() && left.ino() == right.ino()
}

fn unchanged(left: &fs::Metadata, right: &fs::Metadata) -> bool {
    same_identity(left, right)
        && left.len() == right.len()
        && left.mtime() == right.mtime()
        && left.mtime_nsec() == right.mtime_nsec()
        && left.ctime() == right.ctime()
        && left.ctime_nsec() == right.ctime_nsec()
}

fn mkdir(directory: &File, entry: &OsStr) -> io::Result<File> {
    let entry_c = name(entry)?;
    if unsafe { libc::mkdirat(directory.as_raw_fd(), entry_c.as_ptr(), 0o700) } != 0 {
        return Err(io::Error::last_os_error());
    }
    child(directory, entry, libc::O_RDONLY | libc::O_DIRECTORY, 0)
}

fn workspace_hidden(entry: &OsStr) -> bool {
    let bytes = entry.as_bytes();
    bytes.starts_with(b".env")
        || matches!(
            bytes,
            b".git" | b".vwacprc.json" | b".mcp.json" | b".shiju" | b".ssh" | b".codex"
                | b".agents" | b".skills"
        )
}

struct Budget {
    bytes: u64,
    entries: usize,
}

impl Default for Budget {
    fn default() -> Self {
        Self { bytes: BYTE_LIMIT, entries: ENTRY_LIMIT }
    }
}

fn copy_directory(
    source: &File,
    destination: &File,
    budget: &mut Budget,
    depth: usize,
    workspace: bool,
    augment: bool,
) -> io::Result<()> {
    if depth > DEPTH_LIMIT {
        return Err(invalid("Auggie snapshot depth limit"));
    }
    let before = source.metadata()?;
    for entry in fs::read_dir(fd_path(source))? {
        let entry = entry?;
        let entry_name = entry.file_name();
        budget.entries =
            budget.entries.checked_sub(1).ok_or_else(|| invalid("Auggie snapshot entry limit"))?;
        if workspace && (workspace_hidden(&entry_name) || (augment && entry_name != "skills")) {
            continue;
        }
        let mut input = child(source, &entry_name, libc::O_RDONLY, 0)?;
        let metadata = input.metadata()?;
        if metadata.is_dir() {
            let output = mkdir(destination, &entry_name)?;
            copy_directory(
                &input,
                &output,
                budget,
                depth + 1,
                workspace,
                workspace && entry_name == ".augment",
            )?;
            output.sync_all()?;
        } else if metadata.is_file()
            && metadata.nlink() == 1
            && !(workspace && entry_name == ".augment")
        {
            if metadata.len() > budget.bytes {
                return Err(invalid("Auggie snapshot byte limit"));
            }
            let mut output = child(
                destination,
                &entry_name,
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
                0o600,
            )?;
            let copied = io::copy(&mut (&mut input).take(budget.bytes + 1), &mut output)?;
            budget.bytes = budget
                .bytes
                .checked_sub(copied)
                .ok_or_else(|| invalid("Auggie snapshot byte limit"))?;
            let after = input.metadata()?;
            if after.nlink() != 1 || copied != metadata.len() || !unchanged(&metadata, &after) {
                return Err(denied("Auggie snapshot source changed while copying"));
            }
            output.flush()?;
            output.sync_all()?;
        } else {
            return Err(denied("Auggie snapshot rejects links and special files"));
        }
    }
    if !unchanged(&before, &source.metadata()?) {
        return Err(denied("Auggie snapshot directory changed while copying"));
    }
    Ok(())
}

/// Copy an authorized workspace into an empty request-owned private directory.
/// Descendant links, hardlinks and special files fail closed. Local credentials,
/// MCP settings and plugin settings are excluded; .augment contributes skills only.
pub fn snapshot_workspace(source: &Path, destination: &Path) -> io::Result<()> {
    if source.starts_with(destination) || destination.starts_with(source) {
        return Err(invalid("Auggie workspace snapshot roots overlap"));
    }
    let source = open_directory(source)?;
    let destination = match open_directory(destination) {
        Ok(directory) => directory,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let parent = open_directory(
                destination.parent().ok_or_else(|| invalid("missing Auggie snapshot parent"))?,
            )?;
            mkdir(
                &parent,
                destination.file_name().ok_or_else(|| invalid("missing Auggie snapshot name"))?,
            )?
        }
        Err(error) => return Err(error),
    };
    private_directory(&destination)?;
    if same_identity(&source.metadata()?, &destination.metadata()?)
        || fs::read_dir(fd_path(&destination))?.next().is_some()
    {
        return Err(invalid("Auggie workspace snapshot destination must be empty"));
    }
    copy_directory(&source, &destination, &mut Budget::default(), 0, true, false)?;
    destination.sync_all()
}

/// Exclusive session history lease. A DIRTY marker is a refusal to resume after
/// an unconfirmed process stop or failed checkpoint, never an executable receipt.
pub struct HistoryLease {
    root: File,
    root_path: PathBuf,
    staged: File,
    staged_path: PathBuf,
    marker: File,
    started: bool,
    reaped: bool,
}

impl HistoryLease {
    pub fn restore(root: PathBuf, staged_history: PathBuf) -> io::Result<Self> {
        if root.starts_with(&staged_history) || staged_history.starts_with(&root) {
            return Err(invalid("Auggie history roots overlap"));
        }
        let directory = open_directory(&root)?;
        private_directory(&directory)?;
        if unsafe { libc::flock(directory.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(io::Error::last_os_error());
        }
        match fs::symlink_metadata(fd_path(&directory).join("DIRTY")) {
            Ok(_) => return Err(denied("Auggie history has an incomplete stop/checkpoint")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let staged = open_directory(&staged_history)?;
        private_directory(&staged)?;
        if fs::read_dir(fd_path(&staged))?.next().is_some() {
            return Err(invalid("Auggie staged history must start empty"));
        }
        match child(&directory, OsStr::new("checkpoint"), libc::O_RDONLY | libc::O_DIRECTORY, 0) {
            Ok(checkpoint) => {
                private_directory(&checkpoint)?;
                let original = checkpoint.metadata()?;
                copy_directory(&checkpoint, &staged, &mut Budget::default(), 0, false, false)?;
                let current = child(
                    &directory,
                    OsStr::new("checkpoint"),
                    libc::O_RDONLY | libc::O_DIRECTORY,
                    0,
                )?;
                if !unchanged(&original, &current.metadata()?) {
                    return Err(denied(
                        "Auggie history checkpoint identity changed during restore",
                    ));
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let mut marker = child(
            &directory,
            OsStr::new("DIRTY"),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
            0o600,
        )?;
        marker.write_all(b"unconfirmed Auggie process/history\n")?;
        marker.sync_all()?;
        directory.sync_all()?;
        Ok(Self {
            root: directory,
            root_path: root,
            staged,
            staged_path: staged_history,
            marker,
            started: false,
            reaped: false,
        })
    }

    fn clear_dirty(&self) -> io::Result<()> {
        let marker = child(&self.root, OsStr::new("DIRTY"), libc::O_RDONLY, 0)?;
        if !same_identity(&marker.metadata()?, &self.marker.metadata()?) {
            return Err(denied("Auggie history marker identity changed"));
        }
        let dirty = CString::new("DIRTY").expect("static history entry");
        if unsafe { libc::unlinkat(self.root.as_raw_fd(), dirty.as_ptr(), 0) } != 0 {
            return Err(io::Error::last_os_error());
        }
        self.root.sync_all()
    }

    fn checkpoint(&self) -> io::Result<()> {
        let root = open_directory(&self.root_path)?;
        let staged = open_directory(&self.staged_path)?;
        if !same_identity(&root.metadata()?, &self.root.metadata()?)
            || !same_identity(&staged.metadata()?, &self.staged.metadata()?)
        {
            return Err(denied("Auggie history directory identity changed"));
        }
        private_directory(&root)?;
        private_directory(&staged)?;
        let temporary = tempfile::Builder::new()
            .prefix(".checkpoint-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(fd_path(&root))?;
        let output = child(
            &root,
            temporary.path().file_name().ok_or_else(|| invalid("missing checkpoint name"))?,
            libc::O_RDONLY | libc::O_DIRECTORY,
            0,
        )?;
        copy_directory(&staged, &output, &mut Budget::default(), 0, false, false)?;
        output.sync_all()?;
        let old =
            match child(&root, OsStr::new("checkpoint"), libc::O_RDONLY | libc::O_DIRECTORY, 0) {
                Ok(checkpoint) => {
                    private_directory(&checkpoint)?;
                    true
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => false,
                Err(error) => return Err(error),
            };
        let from =
            name(temporary.path().file_name().ok_or_else(|| invalid("missing checkpoint name"))?)?;
        let to = CString::new("checkpoint").expect("static history entry");
        let flags = if old { libc::RENAME_EXCHANGE } else { libc::RENAME_NOREPLACE };
        if unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                root.as_raw_fd(),
                from.as_ptr(),
                root.as_raw_fd(),
                to.as_ptr(),
                flags,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        root.sync_all()?;
        self.clear_dirty()
    }
}

impl ProcessLease for HistoryLease {
    fn started(&mut self) {
        self.started = true;
    }

    fn reaped(&mut self) {
        if !self.started || self.reaped {
            return;
        }
        self.reaped = true;
        if let Err(error) = self.checkpoint() {
            // No paths or persisted content are logged. Keep DIRTY so the next
            // request refuses rather than treating an incomplete copy as history.
            tracing::warn!(target: "vw_acp", kind = ?error.kind(), "Auggie history checkpoint failed; resume remains blocked");
        }
    }
}

impl Drop for HistoryLease {
    fn drop(&mut self) {
        if !self.started {
            let _ = self.clear_dirty();
        }
    }
}

#[cfg(test)]
#[path = "auggie_linux_io_tests.rs"]
mod tests;

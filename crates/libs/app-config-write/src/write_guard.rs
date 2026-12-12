pub use crate::WriteError;
use std::{
    collections::HashSet,
    ffi::{CString, OsStr, OsString},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
        },
    },
    path::{Component, Path},
    sync::{
        Condvar, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};
use vw_api_app_identity::{AppId};

#[derive(Clone, Copy, Debug)]
pub enum FilePrivacy {
    Private,
    Shared,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum LockKey {
    App(AppId),
    Directory(u64, u64),
}

type LockTable = (Mutex<HashSet<LockKey>>, Condvar);
fn locks() -> &'static LockTable {
    static LOCKS: OnceLock<LockTable> = OnceLock::new();
    LOCKS.get_or_init(|| (Mutex::new(HashSet::new()), Condvar::new()))
}

#[derive(Debug)]
pub struct AppWriteGuard {
    pub directory: File,
    additional: Vec<File>,
    targets: Vec<DirectoryTarget>,
    keys: Vec<LockKey>,
}

pub fn lock_app(app: AppId, directory: &Path) -> Result<AppWriteGuard, WriteError> {
    let directory = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(directory)
        .map_err(|_| WriteError::InvalidResource)?;
    lock_directory(app, directory)
}

#[derive(Debug)]
pub struct DirectoryTarget {
    pub key: OsString,
    pub directory: usize,
    pub name: OsString,
}
pub fn lock_directory(app: AppId, directory: File) -> Result<AppWriteGuard, WriteError> {
    lock_directories(app, directory, Vec::new(), Vec::new())
}
pub fn lock_directories(
    app: AppId,
    directory: File,
    additional: Vec<File>,
    targets: Vec<DirectoryTarget>,
) -> Result<AppWriteGuard, WriteError> {
    let mut keys = vec![LockKey::App(app)];
    for dir in std::iter::once(&directory).chain(&additional) {
        let metadata = dir.metadata().map_err(|_| WriteError::Io)?;
        if !metadata.is_dir()
            || (!additional.is_empty()
                && (metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o022 != 0))
        {
            return Err(WriteError::InvalidResource);
        }
        let key = LockKey::Directory(metadata.dev(), metadata.ino());
        if keys.contains(&key) {
            return Err(WriteError::InvalidResource);
        }
        keys.push(key);
    }
    let mut names = HashSet::new();
    let mut physical = HashSet::new();
    for target in &targets {
        checked_name(&target.key)?;
        checked_name(&target.name)?;
        if target.directory > additional.len()
            || !names.insert(&target.key)
            || !physical.insert((target.directory, &target.name))
        {
            return Err(WriteError::InvalidResource);
        }
    }
    let (held, released) = locks();
    let mut held = held.lock().unwrap_or_else(|e| e.into_inner());
    while keys.iter().any(|key| held.contains(key)) {
        held = released.wait(held).unwrap_or_else(|e| e.into_inner());
    }
    held.extend(keys.iter().cloned());
    Ok(AppWriteGuard { directory, additional, targets, keys })
}

impl Drop for AppWriteGuard {
    fn drop(&mut self) {
        let (held, released) = locks();
        let mut held = held.lock().unwrap_or_else(|e| e.into_inner());
        for key in &self.keys {
            held.remove(key);
        }
        released.notify_all();
    }
}

impl AppWriteGuard {
    pub fn retained_directory(&self) -> &File {
        &self.directory
    }

    pub fn app(&self) -> AppId {
        match self.keys[0] {
            LockKey::App(app) => app,
            _ => unreachable!(),
        }
    }
    pub fn write(
        &mut self,
        name: &OsStr,
        bytes: &[u8],
        privacy: FilePrivacy,
    ) -> Result<(), WriteError> {
        self.stage_one(name, bytes, privacy)?.commit()
    }

    pub fn directories(&self) -> impl Iterator<Item = &File> {
        std::iter::once(&self.directory).chain(&self.additional)
    }
    pub fn directory_at(&self, index: usize) -> Result<&File, WriteError> {
        if index == 0 {
            Ok(&self.directory)
        } else {
            self.additional.get(index - 1).ok_or(WriteError::InvalidResource)
        }
    }
    pub(super) fn resolve<'a>(&'a self, name: &'a OsStr) -> Result<(usize, &'a OsStr), WriteError> {
        checked_name(name)?;
        if self.targets.is_empty() {
            return Ok((0, name));
        }
        self.targets
            .iter()
            .find(|t| t.key == name)
            .map(|t| (t.directory, t.name.as_os_str()))
            .ok_or(WriteError::InvalidResource)
    }
    pub fn read(&self, name: &OsStr) -> Result<Option<Vec<u8>>, WriteError> {
        let (index, name) = self.resolve(name)?;
        read_from(self.directory_at(index)?, name)
    }

    pub(super) fn stage_one(
        &self,
        name: &OsStr,
        bytes: &[u8],
        privacy: FilePrivacy,
    ) -> Result<PreparedWrite<'_>, WriteError> {
        let (index, name) = self.resolve(name)?;
        prepare(self.directory_at(index)?, name, bytes, privacy)
    }
}

pub fn read_from(directory: &File, name: &OsStr) -> Result<Option<Vec<u8>>, WriteError> {
    read_child(directory, &checked_name(name)?)
}

pub fn read_staged(directory: &File, name: &OsStr) -> Result<Option<Vec<u8>>, WriteError> {
    if !name.as_bytes().starts_with(b".shiju-live-") || name.as_bytes().contains(&b'/') {
        return Err(WriteError::InvalidResource);
    }
    let name = CString::new(name.as_bytes()).map_err(|_| WriteError::InvalidResource)?;
    read_child(directory, &name)
}

fn read_child(directory: &File, name: &CString) -> Result<Option<Vec<u8>>, WriteError> {
    let raw = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
        )
    };
    if raw < 0 {
        return if std::io::Error::last_os_error().kind() == std::io::ErrorKind::NotFound {
            Ok(None)
        } else {
            Err(WriteError::InvalidResource)
        };
    }
    let file = unsafe { File::from_raw_fd(raw) };
    let metadata = file.metadata().map_err(|_| WriteError::Io)?;
    if !metadata.is_file() || metadata.len() > 1024 * 1024 {
        return Err(WriteError::InvalidResource);
    }
    let mut bytes = Vec::new();
    file.take(1024 * 1024 + 1).read_to_end(&mut bytes).map_err(|_| WriteError::Io)?;
    if bytes.len() > 1024 * 1024 {
        return Err(WriteError::InvalidResource);
    }
    Ok(Some(bytes))
}

#[cfg(target_os = "macos")]
pub fn prepare_private_child<'a>(
    directory: &'a File,
    name: &OsStr,
    bytes: &[u8],
) -> Result<PreparedWrite<'a>, WriteError> {
    prepare(directory, name, bytes, FilePrivacy::Private)
}

pub fn prepare<'a>(
    directory: &'a File,
    name: &OsStr,
    bytes: &[u8],
    privacy: FilePrivacy,
) -> Result<PreparedWrite<'a>, WriteError> {
    let name = checked_name(name)?;
    let fd = directory.as_raw_fd();
    let mut metadata = std::mem::MaybeUninit::<libc::stat>::uninit();
    let result = unsafe {
        libc::fstatat(fd, name.as_ptr(), metadata.as_mut_ptr(), libc::AT_SYMLINK_NOFOLLOW)
    };
    let existing = if result == 0 {
        let metadata = unsafe { metadata.assume_init() };
        if metadata.st_mode & libc::S_IFMT != libc::S_IFREG {
            return Err(WriteError::InvalidResource);
        }
        Some(u32::from(metadata.st_mode) & 0o777)
    } else if std::io::Error::last_os_error().kind() == std::io::ErrorKind::NotFound {
        None
    } else {
        return Err(WriteError::Io);
    };
    let mode = match privacy {
        FilePrivacy::Private => 0o600,
        FilePrivacy::Shared => existing.unwrap_or(0o600),
    };
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    for _ in 0..32 {
        let temp = CString::new(format!(
            ".shiju-live-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ))
        .expect("ASCII name");
        if temp == name {
            continue;
        }
        let raw = unsafe {
            libc::openat(
                fd,
                temp.as_ptr(),
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                0o600 as libc::c_uint,
            )
        };
        if raw < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::AlreadyExists {
                continue;
            }
            return Err(WriteError::Io);
        }
        let mut file = unsafe { File::from_raw_fd(raw) };
        let staged = file
            .write_all(bytes)
            .and_then(|()| file.set_permissions(fs::Permissions::from_mode(mode)))
            .and_then(|()| file.sync_all());
        let result = staged.map_err(|_| WriteError::Io).map(|()| PreparedWrite {
            directory,
            temp: temp.clone(),
            name: name.clone(),
            retain: false,
            delete: false,
        });
        if result.is_err() {
            unsafe {
                libc::unlinkat(fd, temp.as_ptr(), 0);
            }
        }
        return result;
    }
    Err(WriteError::Io)
}

fn checked_name(name: &OsStr) -> Result<CString, WriteError> {
    if name.as_bytes().starts_with(b".shiju-live-") {
        return Err(WriteError::InvalidResource);
    }
    let mut components = Path::new(name).components();
    if !matches!(components.next(), Some(Component::Normal(part)) if part == name)
        || components.next().is_some()
    {
        return Err(WriteError::InvalidResource);
    }
    CString::new(name.as_bytes()).map_err(|_| WriteError::InvalidResource)
}

pub struct PreparedWrite<'a> {
    pub directory: &'a File,
    pub temp: CString,
    pub name: CString,
    pub retain: bool,
    pub delete: bool,
}
impl PreparedWrite<'_> {
    pub fn set_modified(&self, modified: std::time::SystemTime) -> Result<(), WriteError> {
        let raw = unsafe {
            libc::openat(
                self.directory.as_raw_fd(),
                self.temp.as_ptr(),
                libc::O_WRONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if raw < 0 {
            return Err(WriteError::Io);
        }
        let file = unsafe { File::from_raw_fd(raw) };
        file.set_times(fs::FileTimes::new().set_modified(modified))
            .and_then(|()| file.sync_all())
            .map_err(|_| WriteError::Io)
    }

    pub fn commit(self) -> Result<(), WriteError> {
        self.publish()
    }
    pub fn publish(&self) -> Result<(), WriteError> {
        let fd = self.directory.as_raw_fd();
        if self.delete {
            if unsafe { libc::unlinkat(fd, self.name.as_ptr(), 0) } != 0
                && std::io::Error::last_os_error().kind() != std::io::ErrorKind::NotFound
            {
                return Err(WriteError::Io);
            }
            return Ok(());
        }
        if unsafe { libc::renameat(fd, self.temp.as_ptr(), fd, self.name.as_ptr()) } == 0 {
            Ok(())
        } else {
            Err(WriteError::Io)
        }
    }
}
impl Drop for PreparedWrite<'_> {
    fn drop(&mut self) {
        if self.retain {
            return;
        }
        unsafe {
            libc::unlinkat(self.directory.as_raw_fd(), self.temp.as_ptr(), 0);
        }
    }
}

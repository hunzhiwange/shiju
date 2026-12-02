//! Handle-relative walks on fixed NTFS drives, with transactional file updates.

use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::mem::size_of;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr::{null, null_mut};

use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    FILE_CASE_SENSITIVE_INFORMATION, FILE_CREATE, FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE,
    FILE_OPEN, FILE_OPEN_REPARSE_POINT, FILE_SYNCHRONOUS_IO_NONALERT, FileCaseSensitiveInformation,
    NtCreateFile, NtQueryInformationFile,
};
use windows_sys::Win32::Foundation::{
    GENERIC_WRITE, INVALID_HANDLE_VALUE, OBJ_CASE_INSENSITIVE, OBJ_DONT_REPARSE,
    RtlNtStatusToDosError, UNICODE_STRING,
};
use windows_sys::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CREATE_NEW, CommitTransaction, CreateFileTransactedW,
    CreateTransaction, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_ID_INFO, FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FILE_TRAVERSE, FILE_TYPE_DISK, FileIdInfo, GetDriveTypeW, GetFileInformationByHandle,
    GetFileInformationByHandleEx, GetFileType, GetFinalPathNameByHandleW,
    GetVolumeInformationByHandleW, OPEN_EXISTING, SYNCHRONIZE, VOLUME_NAME_GUID,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;
use windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED;

fn denied(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

pub(crate) fn normalize(path: &Path) -> io::Result<PathBuf> {
    let mut components = path.components();
    let drive = match components.next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) if drive.is_ascii_alphabetic() => {
                drive.to_ascii_uppercase()
            }
            _ => return Err(denied("ACP requires a local drive path")),
        },
        _ => return Err(denied("Path must be absolute")),
    };
    if components.next() != Some(Component::RootDir) {
        return Err(denied("Path must be absolute"));
    }
    let mut normalized = drive_root(drive);
    for component in components {
        match component {
            Component::Normal(name) => {
                validate_name(name)?;
                normalized.push(name);
            }
            Component::CurDir => {}
            Component::ParentDir if normalized.parent().is_some() => {
                normalized.pop();
            }
            _ => return Err(denied("ACP path traverses above the drive root")),
        }
    }
    Ok(normalized)
}

fn drive_root(drive: u8) -> PathBuf {
    PathBuf::from(format!("{}:\\", char::from(drive)))
}

fn validate_name(name: &OsStr) -> io::Result<()> {
    let name = name.to_str().ok_or_else(|| denied("Invalid Windows file name"))?;
    let stem = name.split('.').next().unwrap_or_default().trim_end_matches(' ');
    let stem = stem.to_ascii_uppercase();
    let serial_device =
        stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT")).is_some_and(|suffix| {
            matches!(
                suffix,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        });
    if name.is_empty()
        || name.ends_with([' ', '.'])
        || name.encode_utf16().count() > 255
        || name.chars().any(|ch| {
            ch < ' ' || matches!(ch, ':' | '\\' | '/' | '<' | '>' | '"' | '|' | '?' | '*')
        })
        || serial_device
        || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
    {
        return Err(denied("ACP rejects Windows device, stream, and ambiguous file names"));
    }
    Ok(())
}

fn windows_equal(left: &OsStr, right: &OsStr) -> bool {
    let left: Vec<_> = left.encode_wide().collect();
    let right: Vec<_> = right.encode_wide().collect();
    // SAFETY: The lengths count the live UTF-16 code units in each buffer.
    unsafe {
        CompareStringOrdinal(
            left.as_ptr(),
            left.len() as i32,
            right.as_ptr(),
            right.len() as i32,
            1,
        ) == CSTR_EQUAL
    }
}

/// Both paths have passed normalize, so each prefix is a local drive letter.
pub(super) fn relative_to(path: &Path, root: &Path) -> Option<PathBuf> {
    let mut path = path.components();
    for part in root.components() {
        let candidate = path.next()?;
        match (part, candidate) {
            (Component::Normal(left), Component::Normal(right)) if windows_equal(left, right) => {}
            (left, right) if left == right => {}
            _ => return None,
        }
    }
    Some(path.as_path().to_owned())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Identity {
    volume: u64,
    file: [u8; 16],
}

impl Identity {
    fn of(file: &File) -> io::Result<Self> {
        let mut info = FILE_ID_INFO::default();
        // SAFETY: info is a writable FILE_ID_INFO buffer and file owns the handle.
        if unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileIdInfo,
                (&mut info as *mut FILE_ID_INFO).cast(),
                size_of::<FILE_ID_INFO>() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { volume: info.VolumeSerialNumber, file: info.FileId.Identifier })
    }
}

struct Directory {
    file: File,
    path: PathBuf,
}

impl Directory {
    fn drive(path: &Path) -> io::Result<Self> {
        let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: wide is a terminated drive-root string.
        if unsafe { GetDriveTypeW(wide.as_ptr()) } != DRIVE_FIXED {
            return Err(denied("ACP requires a fixed local drive"));
        }
        let file = OpenOptions::new()
            .access_mode(FILE_TRAVERSE | FILE_READ_ATTRIBUTES | SYNCHRONIZE)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        attributes(&file, true)?;
        let path = final_path(&file)?;
        // A substituted drive can identify a directory within a volume, not its root.
        if path.parent().is_some()
            || !matches!(path.components().next(), Some(Component::Prefix(prefix))
                if matches!(prefix.kind(), Prefix::Verbatim(name)
                    if name.to_str().is_some_and(|name| name.starts_with("Volume{") && name.ends_with('}'))))
        {
            return Err(denied("ACP drive must identify the volume root"));
        }
        let mut fs_name = [0u16; 16];
        // SAFETY: The file handle and filesystem name buffer are live. Other outputs are optional.
        if unsafe {
            GetVolumeInformationByHandleW(
                file.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                fs_name.as_mut_ptr(),
                fs_name.len() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if !fs_name.starts_with(&[b'N' as u16, b'T' as u16, b'F' as u16, b'S' as u16, 0]) {
            return Err(denied("ACP workspace paths require NTFS"));
        }
        verify_case_insensitive(&file)?;
        Ok(Self { file, path })
    }

    fn open_child(&self, name: &OsStr, create: bool) -> io::Result<Self> {
        let file = open_at(
            &self.file,
            name,
            FILE_TRAVERSE | FILE_READ_ATTRIBUTES,
            FILE_DIRECTORY_FILE,
            create,
        )?;
        attributes(&file, true)?;
        verify_case_insensitive(&file)?;
        let path = self.verify_child(&file, name)?;
        Ok(Self { file, path })
    }

    fn verify_child(&self, file: &File, name: &OsStr) -> io::Result<PathBuf> {
        let path = final_path(file)?;
        if path.parent() != Some(&self.path)
            || !path.file_name().is_some_and(|actual| windows_equal(actual, name))
        {
            return Err(denied("ACP rejected a redirected path or short-name alias"));
        }
        Ok(path)
    }
}

fn verify_case_insensitive(file: &File) -> io::Result<()> {
    let mut info = FILE_CASE_SENSITIVE_INFORMATION::default();
    let mut status_block = IO_STATUS_BLOCK::default();
    // SAFETY: The handle and writable output buffers are live for the call.
    unsafe {
        let status = NtQueryInformationFile(
            file.as_raw_handle(),
            &mut status_block,
            (&mut info as *mut FILE_CASE_SENSITIVE_INFORMATION).cast(),
            size_of::<FILE_CASE_SENSITIVE_INFORMATION>() as u32,
            FileCaseSensitiveInformation,
        );
        if status < 0 {
            return Err(io::Error::from_raw_os_error(RtlNtStatusToDosError(status) as i32));
        }
    }
    if info.Flags != 0 {
        return Err(denied("ACP rejects case-sensitive Windows directories"));
    }
    Ok(())
}

fn attributes(file: &File, directory: bool) -> io::Result<()> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: file owns the handle and info is a writable BY_HANDLE_FILE_INFORMATION buffer.
    unsafe {
        if GetFileType(file.as_raw_handle()) != FILE_TYPE_DISK {
            return Err(denied("ACP requires disk files"));
        }
        if GetFileInformationByHandle(file.as_raw_handle(), &mut info) == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0) != directory
        || (!directory && info.nNumberOfLinks != 1)
    {
        return Err(denied(
            "ACP requires ordinary files and directories without reparse points or file hard links",
        ));
    }
    Ok(())
}

fn final_path(file: &File) -> io::Result<PathBuf> {
    let mut buf = vec![0u16; 512];
    loop {
        // SAFETY: The handle and writable buffer are live for the call.
        let len = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle(),
                buf.as_mut_ptr(),
                buf.len() as u32,
                VOLUME_NAME_GUID,
            )
        } as usize;
        if len == 0 {
            return Err(io::Error::last_os_error());
        }
        if len < buf.len() {
            return Ok(PathBuf::from(OsString::from_wide(&buf[..len])));
        }
        buf.resize(len + 1, 0);
    }
}

fn open_at(
    parent: &File,
    name: &OsStr,
    access: u32,
    options: u32,
    create: bool,
) -> io::Result<File> {
    let mut name: Vec<_> = name.encode_wide().collect();
    let byte_len = (name.len() * size_of::<u16>()) as u16;
    let name =
        UNICODE_STRING { Length: byte_len, MaximumLength: byte_len, Buffer: name.as_mut_ptr() };
    let attrs = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: parent.as_raw_handle(),
        ObjectName: &name,
        Attributes: OBJ_CASE_INSENSITIVE | OBJ_DONT_REPARSE,
        ..Default::default()
    };
    let mut handle = null_mut();
    let mut status_block = IO_STATUS_BLOCK::default();
    // SAFETY: The object name is a single validated component. The parent and buffers
    // remain live, and a successful call returns a new owned synchronous file handle.
    unsafe {
        let status = NtCreateFile(
            &mut handle,
            access | SYNCHRONIZE,
            &attrs,
            &mut status_block,
            null(),
            FILE_ATTRIBUTE_NORMAL,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            if create { FILE_CREATE } else { FILE_OPEN },
            options | FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
            null(),
            0,
        );
        if status < 0 {
            return Err(io::Error::from_raw_os_error(RtlNtStatusToDosError(status) as i32));
        }
        Ok(File::from_raw_handle(handle))
    }
}

// Keep all ancestor handles alive without delete sharing until the operation ends.
struct Walk(Vec<Directory>);

impl Walk {
    fn open(root: &Path, expected: Option<Identity>) -> io::Result<Self> {
        let mut components = root.components();
        let (Some(Component::Prefix(prefix)), Some(Component::RootDir)) =
            (components.next(), components.next())
        else {
            return Err(denied("ACP requires an absolute local drive root"));
        };
        let Prefix::Disk(drive) = prefix.kind() else {
            return Err(denied("ACP requires a local drive path"));
        };
        let mut walk = Self(vec![Directory::drive(&drive_root(drive))?]);
        for component in components {
            walk.descend(component.as_os_str(), false)?;
        }
        if let Some(expected) = expected {
            if Identity::of(&walk.parent().file)? != expected {
                return Err(denied("ACP workspace identity changed"));
            }
        }
        Ok(walk)
    }

    fn parent(&self) -> &Directory {
        self.0.last().expect("walk starts at a drive root")
    }

    fn descend(&mut self, name: &OsStr, create: bool) -> io::Result<()> {
        let child = self.parent().open_child(name, create)?;
        self.0.push(child);
        Ok(())
    }
}

pub(crate) fn root_identity(root: &Path) -> io::Result<Identity> {
    Identity::of(&Walk::open(root, None)?.parent().file)
}

pub(super) fn read(root: &Path, expected: Option<Identity>, target: &Path) -> io::Result<String> {
    let (parents, name) = split_target(target)?;
    let mut walk = Walk::open(root, expected)?;
    for component in parents.components() {
        walk.descend(component.as_os_str(), false)?;
    }
    let parent = walk.parent();
    let mut file = open_at(
        &parent.file,
        name,
        FILE_READ_DATA | FILE_READ_ATTRIBUTES,
        FILE_NON_DIRECTORY_FILE,
        false,
    )?;
    attributes(&file, false)?;
    parent.verify_child(&file, name)?;
    let mut content = String::new();
    file.read_to_string(&mut content)?;
    Ok(content)
}

fn split_target(relative: &Path) -> io::Result<(&Path, &OsStr)> {
    relative.parent().zip(relative.file_name()).ok_or_else(|| denied("ACP requires a file path"))
}

pub(crate) struct PendingWrite {
    walk: Walk,
    missing: Vec<OsString>,
    name: OsString,
    existing: Option<(File, Identity)>,
}

impl PendingWrite {
    pub(crate) fn prepare(
        root: &Path,
        expected: Option<Identity>,
        target: &Path,
    ) -> io::Result<Self> {
        let (parents, name) = split_target(target)?;
        let mut walk = Walk::open(root, expected)?;
        let mut parents = parents.components();
        let mut missing = Vec::new();
        for component in parents.by_ref() {
            match walk.descend(component.as_os_str(), false) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    missing.push(component.as_os_str().to_owned());
                    missing.extend(parents.map(|part| part.as_os_str().to_owned()));
                    break;
                }
                Err(error) => return Err(error),
            }
        }
        let parent = walk.parent();
        let existing = if missing.is_empty() {
            match open_at(&parent.file, name, FILE_READ_ATTRIBUTES, FILE_NON_DIRECTORY_FILE, false)
            {
                Ok(file) => {
                    attributes(&file, false)?;
                    parent.verify_child(&file, name)?;
                    let id = Identity::of(&file)?;
                    Some((file, id))
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error),
            }
        } else {
            None
        };
        Ok(Self { walk, missing, name: name.to_owned(), existing })
    }

    pub(super) fn write(self, content: &[u8]) -> io::Result<()> {
        self.update(|file| {
            file.set_len(0)?;
            file.write_all(content)
        })
    }

    pub(crate) fn update(
        mut self,
        write: impl FnOnce(&mut File) -> io::Result<()>,
    ) -> io::Result<()> {
        for name in &self.missing {
            self.walk.descend(name, true)?;
        }
        let parent = self.walk.parent();
        let path = parent.path.join(&self.name);
        let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        // Update the original file object in a transaction, preserving its ACL and
        // rolling back both a partial write and any unverified file creation.
        // SAFETY: No optional transaction parameters are supplied and the pathname
        // is terminated. Successful calls return new handles owned by this function.
        let transaction = unsafe {
            let handle = CreateTransaction(null_mut(), null_mut(), 0, 0, 0, 0, null());
            if handle == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            OwnedHandle::from_raw_handle(handle)
        };
        let mut file = unsafe {
            let handle = CreateFileTransactedW(
                path.as_ptr(),
                GENERIC_WRITE | FILE_READ_ATTRIBUTES,
                FILE_SHARE_READ,
                null(),
                if self.existing.is_some() { OPEN_EXISTING } else { CREATE_NEW },
                FILE_FLAG_OPEN_REPARSE_POINT,
                null_mut(),
                transaction.as_raw_handle(),
                null(),
                null(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            File::from_raw_handle(handle)
        };
        attributes(&file, false)?;
        parent.verify_child(&file, &self.name)?;
        if let Some((_original, expected)) = self.existing {
            if Identity::of(&file)? != expected {
                return Err(denied("ACP write target identity changed"));
            }
        }
        let result = write(&mut file);
        drop(file);
        // Closing an uncommitted transaction rolls it back.
        result?;
        // SAFETY: The transaction handle is live and its transacted file has been closed.
        if unsafe { CommitTransaction(transaction.as_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

//! Current-user Windows state directories with protected, inheritable DACLs.

use std::{
    ffi::{OsStr, c_void},
    fs::{File, OpenOptions},
    io,
    os::windows::{
        ffi::OsStrExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Component, Path, PathBuf, Prefix},
    ptr::{null, null_mut},
};

use windows_sys::{
    Wdk::{
        Foundation::OBJECT_ATTRIBUTES,
        Storage::FileSystem::{
            FILE_CREATE, FILE_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_IF, FILE_OPEN_REPARSE_POINT,
            FILE_SYNCHRONOUS_IO_NONALERT, NTCREATEFILE_CREATE_DISPOSITION, NtCreateFile,
        },
    },
    Win32::{
        Foundation::{
            HANDLE, INVALID_HANDLE_VALUE, LocalFree, OBJ_CASE_INSENSITIVE, OBJ_DONT_REPARSE,
            RtlNtStatusToDosError, UNICODE_STRING,
        },
        Security::{
            ACCESS_ALLOWED_ACE, ACL,
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                GetSecurityInfo, SDDL_REVISION_1, SE_FILE_OBJECT,
            },
            CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, EqualSid, GetAce,
            GetSecurityDescriptorControl, GetSecurityDescriptorOwner, GetTokenInformation,
            INHERITED_ACE, OBJECT_INHERIT_ACE, OWNER_SECURITY_INFORMATION, PSID, SE_DACL_PROTECTED,
            SECURITY_MAX_SID_SIZE, TOKEN_QUERY, TOKEN_USER, TokenUser,
        },
        Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, CreateFileW, DELETE, FILE_ALL_ACCESS,
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO,
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TRAVERSE, FileDispositionInfo,
            GetFileInformationByHandle, GetFinalPathNameByHandleW, OPEN_EXISTING, READ_CONTROL,
            SYNCHRONIZE, SetFileInformationByHandle, VOLUME_NAME_GUID,
        },
        System::{
            IO::IO_STATUS_BLOCK,
            SystemServices::ACCESS_ALLOWED_ACE_TYPE,
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    },
};

const TRAVERSE: u32 = FILE_READ_ATTRIBUTES | FILE_TRAVERSE;
const SHARE: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE;

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn denied(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

/// Create the leaf with the private DACL or verify an existing leaf without changing it.
/// All ancestors must exist as ordinary directories on a local volume.
pub fn create_or_verify(path: &Path) -> io::Result<()> {
    DirectoryGuard::open_private(path, true).map(|_| ())
}

/// Hold an ordinary local directory and its ancestors against rename and deletion.
pub struct DirectoryGuard {
    directory: OwnedHandle,
    parents: Vec<OwnedHandle>,
}

impl DirectoryGuard {
    /// Open and hold a current-user private directory and its local ancestors.
    pub fn open_private(path: &Path, create: bool) -> io::Result<Self> {
        let (parents, name) = open_parent(path)?;
        let acl = PrivateAcl::new()?;
        let (disposition, security) = if create {
            (FILE_OPEN_IF, Some(&acl))
        } else {
            (FILE_OPEN, None)
        };
        let directory =
            open_directory(parent_handle(&parents), name, disposition, READ_CONTROL, security)?;
        acl.verify(directory.as_raw_handle(), PrivateObject::Directory)?;
        Ok(Self { directory, parents })
    }

    pub fn verify_private(&self) -> io::Result<()> {
        PrivateAcl::new()?.verify(self.directory.as_raw_handle(), PrivateObject::Directory)
    }

    pub fn open(path: &Path) -> io::Result<Self> {
        let mut components = path.components();
        if let Some(Component::Prefix(prefix)) = components.next()
            && let Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) = prefix.kind()
            && components.next() == Some(Component::RootDir)
            && components.next().is_none()
        {
            return Ok(Self { directory: open_drive(drive)?, parents: Vec::new() });
        }
        let (parents, name) = open_parent(path)?;
        let directory = open_directory(parent_handle(&parents), name, FILE_OPEN, 0, None)?;
        Ok(Self { directory, parents })
    }

    /// Include the full chain so replacing an ancestor also changes the identity.
    pub fn identity(&self) -> io::Result<Vec<(u32, u32, u32)>> {
        self.parents
            .iter()
            .chain(std::iter::once(&self.directory))
            .map(|handle| directory_identity(handle.as_raw_handle()))
            .collect()
    }
}

/// An exclusively created private directory. Dropping it removes its contents.
pub struct PrivateTempDir {
    path: PathBuf,
    directory: Option<OwnedHandle>,
    parents: Vec<OwnedHandle>,
}

impl PrivateTempDir {
    /// Create a fresh directory under an existing local parent.
    pub fn new_in(parent: &Path, prefix: &str) -> io::Result<Self> {
        let acl = PrivateAcl::new()?;
        // Validate the generated name before touching the filesystem.
        let mut random = [0; 16];
        getrandom::fill(&mut random).map_err(io::Error::other)?;
        let suffix = u128::from_ne_bytes(random);
        let path = parent.join(format!("{prefix}{suffix:032x}"));
        if path.parent() != Some(parent) {
            return Err(invalid("invalid Windows private temporary directory prefix"));
        }
        let (parents, name) = open_parent(&path)?;
        let parent = parent_handle(&parents);
        let directory = open_directory(parent, name, FILE_CREATE, READ_CONTROL, Some(&acl))?;
        if let Err(error) = acl.verify(directory.as_raw_handle(), PrivateObject::Directory) {
            let _ = remove_empty_directory(parent, name, directory);
            return Err(error);
        }
        Ok(Self { path, directory: Some(directory), parents })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for PrivateTempDir {
    fn drop(&mut self) {
        let _ = self.remove();
    }
}

impl PrivateTempDir {
    fn remove(&mut self) -> io::Result<()> {
        use std::os::windows::fs::MetadataExt;

        let directory = self.directory.take().unwrap();
        // Hold the original directory and its ancestors while removing contents.
        for child in std::fs::read_dir(&self.path)? {
            let child = child?.path();
            if std::fs::symlink_metadata(&child)?.file_attributes() & FILE_ATTRIBUTE_DIRECTORY != 0
            {
                std::fs::remove_dir_all(child)?;
            } else {
                std::fs::remove_file(child)?;
            }
        }
        remove_empty_directory(
            parent_handle(&self.parents),
            self.path.file_name().unwrap(),
            directory,
        )
    }
}

fn remove_empty_directory(parent: HANDLE, name: &OsStr, directory: OwnedHandle) -> io::Result<()> {
    let identity = directory_identity(directory.as_raw_handle())?;
    drop(directory);
    // Reopen with DELETE after releasing the share lock, then remove by handle
    // only if the name still refers to this lease's directory.
    let directory = open_directory(parent, name, FILE_OPEN, DELETE, None)?;
    let handle = directory.as_raw_handle();
    if directory_identity(handle)? != identity {
        return Err(denied("Windows temporary directory changed during cleanup"));
    }
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: handle grants DELETE and disposition stays live through the call.
    if unsafe {
        SetFileInformationByHandle(
            handle,
            FileDispositionInfo,
            (&raw const disposition).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Check a newly opened credential file before writing sensitive bytes. The file must
/// be an ordinary, singly linked file with access restricted to the current user.
pub fn verify_credential_file(file: &File) -> io::Result<()> {
    let handle = file.as_raw_handle();
    let info = file_info(handle)?;
    if info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) != 0
        || info.nNumberOfLinks != 1
    {
        return Err(denied("invalid Windows private credential file"));
    }
    PrivateAcl::new()?.verify(handle, PrivateObject::Credential)
}

/// Open a private file in a directory whose path is held by the caller. With
/// `lock`, create the empty lock file if necessary and allow advisory locking.
pub fn open_credential_file(path: &Path, lock: bool) -> io::Result<File> {
    validate_file_name(path.file_name().ok_or_else(|| invalid("missing Windows file name"))?)?;
    let file = OpenOptions::new()
        .read(true)
        .write(lock)
        .create(lock)
        .truncate(false)
        .share_mode(if lock { SHARE } else { FILE_SHARE_READ })
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    verify_credential_file(&file)?;
    Ok(file)
}

/// Reject alternate data streams, ambiguous Win32 spellings and reserved device names.
pub fn validate_file_name(name: &OsStr) -> io::Result<()> {
    if Path::new(name).file_name() != Some(name) {
        return Err(invalid("invalid Windows private path component"));
    }
    component_name(name).map(|_| ())
}

fn component_name(name: &OsStr) -> io::Result<Vec<u16>> {
    let wide: Vec<_> = name.encode_wide().collect();
    if wide.is_empty()
        || wide
            .iter()
            .any(|&c| c < 32 || b"<>:\"/\\|?*".iter().any(|&invalid| u16::from(invalid) == c))
        || matches!(wide.last().copied(), Some(32 | 46))
    {
        return Err(invalid("invalid Windows private path component"));
    }
    let stem = name.to_string_lossy().split('.').next().unwrap().trim_end().to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(
                &stem[3..],
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
    {
        return Err(invalid("reserved Windows private path component"));
    }
    Ok(wide)
}

fn open_parent(path: &Path) -> io::Result<(Vec<OwnedHandle>, &OsStr)> {
    let name = path.file_name().ok_or_else(|| invalid("missing Windows private directory name"))?;
    let mut components = path.components();
    let drive = match components.next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => drive,
            _ => return Err(invalid("Windows private path must use a local drive")),
        },
        _ => return Err(invalid("Windows private path must be absolute")),
    };
    if components.next() != Some(Component::RootDir) {
        return Err(invalid("Windows private path must be absolute"));
    }
    if components.next_back() != Some(Component::Normal(name))
        || components.clone().any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(invalid("invalid Windows private path"));
    }
    validate_file_name(name)?;
    let mut parents = vec![open_drive(drive)?];
    for component in components {
        let parent =
            open_directory(parent_handle(&parents), component.as_os_str(), FILE_OPEN, 0, None)?;
        parents.push(parent);
    }
    Ok((parents, name))
}

fn parent_handle(parents: &[OwnedHandle]) -> HANDLE {
    parents.last().unwrap().as_raw_handle()
}

fn open_drive(drive: u8) -> io::Result<OwnedHandle> {
    let root = [u16::from(drive), ':' as u16, '\\' as u16, 0];
    // SAFETY: root is NUL terminated and CreateFileW returns a new owned handle.
    let raw = unsafe {
        CreateFileW(
            root.as_ptr(),
            TRAVERSE,
            SHARE,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: CreateFileW returned a valid handle.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
    verify_ordinary_directory(raw)?;
    // Reject drive aliases that resolve to a subdirectory and remote filesystems.
    let mut resolved = [0; 64];
    // SAFETY: resolved is writable for the supplied length.
    let len = unsafe {
        GetFinalPathNameByHandleW(
            raw,
            resolved.as_mut_ptr(),
            resolved.len() as u32,
            VOLUME_NAME_GUID,
        )
    } as usize;
    if len == 0 {
        return Err(io::Error::last_os_error());
    }
    let prefix: Vec<u16> = r"\\?\Volume{".encode_utf16().collect();
    let suffix: Vec<u16> = r"}\".encode_utf16().collect();
    if len != prefix.len() + 36 + suffix.len()
        || !resolved[..len].starts_with(&prefix)
        || !resolved[..len].ends_with(&suffix)
    {
        return Err(denied("redirected Windows private volume root"));
    }
    Ok(handle)
}

fn open_directory(
    parent: HANDLE,
    name: &OsStr,
    disposition: NTCREATEFILE_CREATE_DISPOSITION,
    extra_access: u32,
    acl: Option<&PrivateAcl>,
) -> io::Result<OwnedHandle> {
    let mut name = component_name(name)?;
    let length = u16::try_from(name.len() * size_of::<u16>())
        .map_err(|_| invalid("Windows private path component is too long"))?;
    let name = UNICODE_STRING { Length: length, MaximumLength: length, Buffer: name.as_mut_ptr() };
    let attributes = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: parent,
        ObjectName: &name,
        Attributes: OBJ_CASE_INSENSITIVE | OBJ_DONT_REPARSE,
        SecurityDescriptor: acl.map_or(null(), |acl| acl.descriptor.0.cast()),
        SecurityQualityOfService: null(),
    };
    let mut handle = null_mut();
    let mut status_block = IO_STATUS_BLOCK::default();
    // SAFETY: parent is held by the caller and all buffers live through this synchronous call.
    // Opening each name relative to its checked parent avoids resolving the path a second time.
    let status = unsafe {
        NtCreateFile(
            &mut handle,
            TRAVERSE | SYNCHRONIZE | extra_access,
            &attributes,
            &mut status_block,
            null(),
            FILE_ATTRIBUTE_DIRECTORY,
            SHARE,
            disposition,
            FILE_DIRECTORY_FILE | FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
            null(),
            0,
        )
    };
    if status < 0 {
        // SAFETY: the status is returned by the native API.
        return Err(io::Error::from_raw_os_error(unsafe { RtlNtStatusToDosError(status) } as i32));
    }
    // SAFETY: the successful call transfers ownership of the returned handle.
    let directory = unsafe { OwnedHandle::from_raw_handle(handle) };
    verify_ordinary_directory(handle)?;
    Ok(directory)
}

fn directory_identity(handle: HANDLE) -> io::Result<(u32, u32, u32)> {
    let info = file_info(handle)?;
    Ok((info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow))
}

fn file_info(handle: HANDLE) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: handle is live and info is writable.
    if unsafe { GetFileInformationByHandle(handle, &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info)
}

fn verify_ordinary_directory(handle: HANDLE) -> io::Result<()> {
    let attrs = file_info(handle)?.dwFileAttributes;
    if attrs & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) != FILE_ATTRIBUTE_DIRECTORY
    {
        return Err(denied("invalid Windows private directory or ancestor"));
    }
    Ok(())
}

struct LocalAllocation(*mut c_void);

impl Drop for LocalAllocation {
    fn drop(&mut self) {
        // SAFETY: this allocation was returned by a Windows API using LocalFree.
        unsafe { LocalFree(self.0) };
    }
}

struct PrivateAcl {
    descriptor: LocalAllocation,
    owner: PSID, // Points into descriptor.
}

#[derive(Clone, Copy)]
enum PrivateObject {
    Directory,
    Credential,
}

impl PrivateAcl {
    fn new() -> io::Result<Self> {
        let mut token = null_mut();
        // SAFETY: token is writable and OpenProcessToken returns a new owned token.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        const TOKEN_WORDS: usize =
            (size_of::<TOKEN_USER>() + SECURITY_MAX_SID_SIZE as usize).div_ceil(size_of::<usize>());
        let mut user = [0usize; TOKEN_WORDS];
        let mut written = 0;
        // SAFETY: user is aligned for TOKEN_USER and sized for the header and maximum SID.
        if unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                user.as_mut_ptr().cast(),
                size_of_val(&user) as u32,
                &mut written,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut sid_string = null_mut();
        // SAFETY: the token API initialized TOKEN_USER in user.
        let user_sid = unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        if unsafe { ConvertSidToStringSidW(user_sid, &mut sid_string) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let _sid_string = LocalAllocation(sid_string.cast());
        // SAFETY: Windows returned a NUL-terminated SID string.
        let sid: String = unsafe { (0..).map(|i| *sid_string.add(i)) }
            .take_while(|&character| character != 0)
            .map(|character| char::from_u32(u32::from(character)).unwrap())
            .collect();
        let sddl: Vec<u16> = format!("O:{sid}D:P(A;OICI;FA;;;{sid})\0").encode_utf16().collect();
        let mut descriptor = null_mut();
        // SAFETY: sddl is NUL terminated and descriptor is writable.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let descriptor = LocalAllocation(descriptor);
        let mut owner = null_mut();
        let mut defaulted = 0;
        // SAFETY: the descriptor owns the SID returned in owner.
        if unsafe { GetSecurityDescriptorOwner(descriptor.0, &mut owner, &mut defaulted) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { descriptor, owner })
    }

    fn verify(&self, handle: HANDLE, object: PrivateObject) -> io::Result<()> {
        let mut descriptor = null_mut();
        let mut owner = null_mut();
        let mut dacl: *mut ACL = null_mut();
        // SAFETY: handle is live and the output pointers are writable.
        let result = unsafe {
            GetSecurityInfo(
                handle,
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &mut owner,
                null_mut(),
                &mut dacl,
                null_mut(),
                &mut descriptor,
            )
        };
        if result != 0 {
            return Err(io::Error::from_raw_os_error(result as i32));
        }
        let descriptor = LocalAllocation(descriptor);
        let mut control = 0;
        let mut revision = 0;
        // SAFETY: the descriptor and its returned ACL and owner pointers remain live.
        if unsafe { GetSecurityDescriptorControl(descriptor.0, &mut control, &mut revision) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let error = || denied("insecure Windows private object DACL or owner");
        // SAFETY: non-null owner and DACL point inside descriptor.
        if (matches!(object, PrivateObject::Directory) && control & SE_DACL_PROTECTED == 0)
            || owner.is_null()
            || unsafe { EqualSid(owner, self.owner) } == 0
            || dacl.is_null()
            || unsafe { (*dacl).AceCount } != 1
        {
            return Err(error());
        }
        let mut ace = null_mut();
        // SAFETY: index zero is valid in the single-entry DACL.
        if unsafe { GetAce(dacl, 0, &mut ace) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: every ACE has a header. Check the type before reading the allowed ACE layout.
        let header = unsafe { &*ace.cast::<windows_sys::Win32::Security::ACE_HEADER>() };
        let flags = u32::from(header.AceFlags);
        let valid_flags = match object {
            PrivateObject::Directory => flags == (OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE),
            PrivateObject::Credential => flags & !INHERITED_ACE == 0,
        };
        if u32::from(header.AceType) != ACCESS_ALLOWED_ACE_TYPE || !valid_flags {
            return Err(error());
        }
        // SAFETY: a trusted kernel descriptor contains an ACCESS_ALLOWED_ACE for this type.
        let ace = unsafe { &*ace.cast::<ACCESS_ALLOWED_ACE>() };
        let sid = (&raw const ace.SidStart).cast_mut().cast();
        if ace.Mask != FILE_ALL_ACCESS || unsafe { EqualSid(sid, self.owner) } == 0 {
            return Err(error());
        }
        Ok(())
    }
}

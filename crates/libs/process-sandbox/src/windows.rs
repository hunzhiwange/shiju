//! Offline Win32 AppContainer launch with handle-only private stdio.

use std::ffi::{OsStr, OsString};
use std::io;
use std::mem::{size_of, size_of_val};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle};
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    DUPLICATE_SAME_ACCESS, DuplicateHandle, GENERIC_READ, GENERIC_WRITE, HANDLE,
    INVALID_HANDLE_VALUE, LocalFree, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
};
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeleteAppContainerProfile, GetAppContainerFolderPath,
};
use windows_sys::Win32::Security::{
    AccessCheck, DACL_SECURITY_INFORMATION, DuplicateToken, EqualSid, FreeSid, GENERIC_MAPPING, GROUP_SECURITY_INFORMATION, GetTokenInformation,
    OWNER_SECURITY_INFORMATION,
    PRIVILEGE_SET, PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES, SecurityImpersonation,
    TOKEN_APPCONTAINER_INFORMATION, TOKEN_DUPLICATE, TOKEN_GROUPS, TOKEN_INFORMATION_CLASS,
    TOKEN_QUERY, TOKEN_USER, TokenAppContainerSid, TokenCapabilities, TokenLogonSid, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_FIRST_PIPE_INSTANCE,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAG_OVERLAPPED, FILE_READ_ATTRIBUTES, FILE_SHARE_READ,
    FILE_SHARE_WRITE, GetFileInformationByHandle, OPEN_EXISTING, READ_CONTROL, WRITE_DAC, WRITE_OWNER,
    PIPE_ACCESS_DUPLEX, PIPE_ACCESS_INBOUND, PIPE_ACCESS_OUTBOUND, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::JobObjects::IsProcessInJob;
use windows_sys::Win32::System::Pipes::{
    CreateNamedPipeW, GetNamedPipeClientProcessId, PIPE_REJECT_REMOTE_CLIENTS,
};
use windows_sys::Win32::System::SystemInformation::{
    GetSystemDirectoryW, GetSystemWindowsDirectoryW,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
    DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess,
    GetCurrentProcessId, InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    OpenProcessToken, PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
    PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    PROC_THREAD_ATTRIBUTE_JOB_LIST, PROC_THREAD_ATTRIBUTE_PARENT_PROCESS,
    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, ResumeThread,
    STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject,
};
use windows_sys::Win32::System::WindowsProgramming::{
    PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT, PROCESS_CREATION_CHILD_PROCESS_RESTRICTED,
};

pub struct Launch {
    pub process: OwnedHandle,
    pub stdin: OwnedHandle,
    pub stdout: OwnedHandle,
    pub stderr: OwnedHandle,
    pub session_pipe: Option<OwnedHandle>,
    pub workspace: Option<PathBuf>,
    pub profile: AppContainerProfile,
}

/// Launch a caller-reviewed native image in a fresh LPAC without network or child-process
/// grants. Files or services needed by the protocol must be mediated by the host. Windows
/// resources explicitly accessible to LPACs and the private profile remain accessible.
/// The caller owns the supplied non-inheritable, kill-on-close job.
pub fn spawn(job: BorrowedHandle<'_>, executable: &Path, args: &[OsString]) -> io::Result<Launch> {
    spawn_impl(job, executable, args, false, false)
}

/// Launch with a fresh scratch cwd inside the request's AppContainer profile.
/// No caller-owned workspace, environment or additional handles are accepted.
pub fn spawn_with_scratch(
    job: BorrowedHandle<'_>,
    executable: &Path,
    args: &[OsString],
) -> io::Result<Launch> {
    spawn_impl(job, executable, args, true, false)
}

/// Give a reviewed LPAC worker one private duplex pipe in addition to stdio.
/// The decimal inherited handle is delivered in SHIJU_ACP_SESSION_PIPE.
pub fn spawn_with_session_pipe(
    job: BorrowedHandle<'_>,
    executable: &Path,
    args: &[OsString],
) -> io::Result<Launch> {
    spawn_impl(job, executable, args, true, true)
}

fn spawn_impl(
    job: BorrowedHandle<'_>,
    executable: &Path,
    args: &[OsString],
    scratch: bool,
    session_pipe: bool,
) -> io::Result<Launch> {
    let local_drive = matches!(
        executable.components().next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    );
    if !executable.is_absolute()
        || !local_drive
        || !executable.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        || !executable.metadata()?.is_file()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a local absolute Windows executable",
        ));
    }
    let image = wide(executable.as_os_str())?;
    let mut command = Vec::new();
    push_argument(&mut command, executable.as_os_str())?;
    for arg in args {
        command.push(b' ' as u16);
        push_argument(&mut command, arg)?;
    }
    command.push(0);

    let nonce = nonce()?;
    let mut profile = AppContainerProfile::new(&nonce)?;
    let folder = profile.folder()?;
    let system = system_directory(GetSystemDirectoryW)?;
    let windows = system_directory(GetSystemWindowsDirectoryW)?;
    let helper_image = wide(system.join("cmd.exe").as_os_str())?;
    let system_cwd = wide(system.as_os_str())?;
    let scratch_cwd = if scratch { Some(profile.create_scratch(&folder)?) } else { None };
    let cwd = scratch_cwd.as_deref().unwrap_or(&system_cwd);
    let mut environment = Vec::new();
    let mut session_env_offset = 0;
    let temp = folder.join("Temp");
    for (name, value) in [
        ("LOCALAPPDATA=", folder.as_path()),
        ("SystemRoot=", windows.as_path()),
        ("TEMP=", temp.as_path()),
        ("TMP=", temp.as_path()),
    ] {
        environment.extend(name.encode_utf16());
        environment.extend(wide(value.as_os_str())?);
        if name == "LOCALAPPDATA=" {
            session_env_offset = environment.len();
        }
    }
    environment.push(0);

    let descriptor = logon_pipe_descriptor()?;
    let (stdin, child_in) = pipe(&nonce, "in", PIPE_ACCESS_OUTBOUND, GENERIC_READ, &descriptor)?;
    let (stdout, child_out) = pipe(&nonce, "out", PIPE_ACCESS_INBOUND, GENERIC_WRITE, &descriptor)?;
    let (stderr, child_err) = pipe(&nonce, "err", PIPE_ACCESS_INBOUND, GENERIC_WRITE, &descriptor)?;
    let (session_pipe, child_session) = if session_pipe {
        let (host, child) = pipe(
            &nonce, "session", PIPE_ACCESS_DUPLEX, GENERIC_READ | GENERIC_WRITE, &descriptor,
        )?;
        (Some(host), Some(child))
    } else {
        (None, None)
    };

    // Keep inheritable copies out of the multi-threaded host's handle table. This
    // process stays suspended and joins the kill-on-close job at creation.
    let job_handles = [job.as_raw_handle()];
    let mut helper_attributes = Attributes::new(1)?;
    helper_attributes.set(PROC_THREAD_ATTRIBUTE_JOB_LIST, &job_handles)?;
    let (helper, _) =
        create(&helper_image, null_mut(), &environment, &system_cwd, &helper_attributes, None)?;
    let helper = HandleHolder(helper);
    let helper_handle = helper.0.as_raw_handle();
    let mut inherited = [null_mut(); 4];
    for (target, source) in inherited.iter_mut().zip([child_in, child_out, child_err].into_iter().chain(child_session)) {
        check(unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                source.as_raw_handle(),
                helper_handle,
                target,
                0,
                1,
                DUPLICATE_SAME_ACCESS,
            )
        })?;
    }
    let stdio = [inherited[0], inherited[1], inherited[2]];
    if session_pipe.is_some() {
        let entry = format!("SHIJU_ACP_SESSION_PIPE={}\0", inherited[3] as usize);
        environment.splice(session_env_offset..session_env_offset, entry.encode_utf16());
    }

    let capabilities = SECURITY_CAPABILITIES { AppContainerSid: profile.sid, ..Default::default() };
    let lpac = PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT;
    let child_policy = PROCESS_CREATION_CHILD_PROCESS_RESTRICTED;
    let mut attributes = Attributes::new(5)?;
    attributes.set(PROC_THREAD_ATTRIBUTE_PARENT_PROCESS, &helper_handle)?;
    if session_pipe.is_some() {
        attributes.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &inherited)?;
    } else {
        attributes.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &stdio)?;
    }
    attributes.set(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &capabilities)?;
    attributes.set(PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY, &lpac)?;
    attributes.set(PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, &child_policy)?;
    let (process, thread) =
        create(&image, command.as_mut_ptr(), &environment, cwd, &attributes, Some(stdio))?;

    // The selected parent supplies the job membership. Check it and the actual
    // token before resuming any code, even on systems with different OS policy.
    let ready = (|| {
        let mut in_job = 0;
        check(unsafe {
            IsProcessInJob(process.as_raw_handle(), job.as_raw_handle(), &mut in_job)
        })?;
        if in_job == 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "isolated process is outside its job",
            ));
        }
        verify_lpac(process.as_raw_handle(), profile.sid, profile.scratch.as_ref().map(|scratch| &scratch.directory))?;
        check(unsafe { TerminateProcess(helper_handle, 0) })?;
        if unsafe { WaitForSingleObject(helper_handle, 5_000) } != WAIT_OBJECT_0 {
            return Err(io::Error::other("Windows isolated handle holder did not exit"));
        }
        if unsafe { ResumeThread(thread.as_raw_handle()) } != 1 {
            return Err(io::Error::other("could not resume the isolated Windows process"));
        }
        Ok(())
    })();
    if let Err(error) = ready {
        // Also cover an unexpected job membership failure while still suspended.
        unsafe {
            TerminateProcess(process.as_raw_handle(), 1);
            WaitForSingleObject(process.as_raw_handle(), 5_000);
        }
        return Err(error);
    }
    let workspace = scratch_cwd.as_ref().map(|path| {
        PathBuf::from(OsString::from_wide(&path[..path.len() - 1]))
    });
    Ok(Launch { process, stdin, stdout, stderr, session_pipe, workspace, profile })
}

struct HandleHolder(OwnedHandle);

impl Drop for HandleHolder {
    fn drop(&mut self) {
        unsafe { TerminateProcess(self.0.as_raw_handle(), 0) };
    }
}

pub struct AppContainerProfile {
    name: Vec<u16>,
    sid: PSID,
    scratch: Option<ScratchDirectory>,
}

struct ScratchDirectory {
    directory: OwnedHandle,
    _ancestors: Vec<OwnedHandle>,
}

// The SID is immutable, private to this uniquely owned profile, and freed only on drop.
unsafe impl Send for AppContainerProfile {}

impl AppContainerProfile {
    fn new(nonce: &str) -> io::Result<Self> {
        let name = wide(OsStr::new(&format!("ShiJu.ACP.{nonce}")))?;
        let mut sid = null_mut();
        let result = unsafe {
            CreateAppContainerProfile(
                name.as_ptr(),
                name.as_ptr(),
                name.as_ptr(),
                null(),
                0,
                &mut sid,
            )
        };
        if result < 0 {
            return Err(hresult(result));
        }
        Ok(Self { name, sid, scratch: None })
    }

    pub fn close(mut self) -> io::Result<()> {
        self.scratch.take();
        let result = unsafe { DeleteAppContainerProfile(self.name.as_ptr()) };
        if result < 0 {
            return Err(hresult(result));
        }
        self.name.clear();
        Ok(())
    }

    fn folder(&self) -> io::Result<PathBuf> {
        let sid = sid_string(self.sid)?;
        let mut folder = null_mut();
        let result = unsafe { GetAppContainerFolderPath(sid.0.cast(), &mut folder) };
        if result < 0 {
            return Err(hresult(result));
        }
        let path = PathBuf::from(OsString::from_wide(unsafe { null_terminated(folder) }));
        unsafe { CoTaskMemFree(folder.cast()) };
        Ok(path)
    }

    fn create_scratch(&mut self, folder: &Path) -> io::Result<Vec<u16>> {
        if !folder.is_absolute()
            || !matches!(folder.components().next(),
                Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
            || folder.components().any(|component| component == Component::ParentDir)
        {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "invalid AppContainer directory"));
        }
        let ancestors: Vec<_> = folder.ancestors().collect();
        let mut guards = Vec::with_capacity(ancestors.len());
        for ancestor in ancestors.into_iter().rev() {
            guards.push(open_ordinary_directory(&wide(ancestor.as_os_str())?, FILE_READ_ATTRIBUTES)?);
        }
        let token = process_token(unsafe { GetCurrentProcess() }, TOKEN_QUERY)?;
        let mut user = [0usize; 32];
        query_token(&token, TokenUser, &mut user)?;
        let user = unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        let user = sid_string(user)?;
        let user = String::from_utf16_lossy(unsafe { null_terminated(user.0.cast()) });
        let package = sid_string(self.sid)?;
        let package = String::from_utf16_lossy(unsafe { null_terminated(package.0.cast()) });
        // The package gets modify rights only in this empty directory.
        let descriptor = security_descriptor(&format!(
            "D:P(A;OICI;FA;;;{user})(A;OICI;0x1301bf;;;{package})(A;;RC;;;OW)"
        ))?;
        let security = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: 0,
        };
        let path = wide(folder.join("Workspace").as_os_str())?;
        check(unsafe { CreateDirectoryW(path.as_ptr(), &security) })?;
        let directory = open_ordinary_directory(&path, READ_CONTROL | FILE_READ_ATTRIBUTES)?;
        self.scratch = Some(ScratchDirectory { directory, _ancestors: guards });
        Ok(path)
    }
}

fn open_ordinary_directory(path: &[u16], access: u32) -> io::Result<OwnedHandle> {
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(), access, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    check(unsafe { GetFileInformationByHandle(handle.as_raw_handle(), &mut info) })?;
    if info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
        != FILE_ATTRIBUTE_DIRECTORY
    {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "invalid AppContainer scratch directory"));
    }
    Ok(handle)
}

impl Drop for AppContainerProfile {
    fn drop(&mut self) {
        self.scratch.take();
        unsafe {
            if !self.name.is_empty() {
                DeleteAppContainerProfile(self.name.as_ptr());
            }
            FreeSid(self.sid);
        }
    }
}

struct Attributes<'a> {
    ptr: LPPROC_THREAD_ATTRIBUTE_LIST,
    _memory: Vec<usize>,
    _values: std::marker::PhantomData<&'a ()>,
}

impl<'a> Attributes<'a> {
    fn new(count: u32) -> io::Result<Self> {
        let mut size = 0;
        unsafe { InitializeProcThreadAttributeList(null_mut(), count, 0, &mut size) };
        if size == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut memory = vec![0usize; size.div_ceil(size_of::<usize>())];
        let ptr = memory.as_mut_ptr().cast();
        check(unsafe { InitializeProcThreadAttributeList(ptr, count, 0, &mut size) })?;
        Ok(Self { ptr, _memory: memory, _values: std::marker::PhantomData })
    }

    fn set<T>(&mut self, attribute: u32, value: &'a T) -> io::Result<()> {
        check(unsafe {
            UpdateProcThreadAttribute(
                self.ptr,
                0,
                attribute as usize,
                std::ptr::from_ref(value).cast(),
                size_of_val(value),
                null_mut(),
                null(),
            )
        })
    }
}

impl Drop for Attributes<'_> {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.ptr) };
    }
}

fn create(
    image: &[u16],
    command: *mut u16,
    environment: &[u16],
    cwd: &[u16],
    attributes: &Attributes<'_>,
    stdio: Option<[HANDLE; 3]>,
) -> io::Result<(OwnedHandle, OwnedHandle)> {
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.lpAttributeList = attributes.ptr;
    if let Some([stdin, stdout, stderr]) = stdio {
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.StartupInfo.hStdInput = stdin;
        startup.StartupInfo.hStdOutput = stdout;
        startup.StartupInfo.hStdError = stderr;
    }
    let mut info = PROCESS_INFORMATION::default();
    check(unsafe {
        CreateProcessW(
            image.as_ptr(),
            command,
            null(),
            null(),
            i32::from(stdio.is_some()),
            CREATE_SUSPENDED
                | CREATE_UNICODE_ENVIRONMENT
                | CREATE_NO_WINDOW
                | EXTENDED_STARTUPINFO_PRESENT,
            environment.as_ptr().cast(),
            cwd.as_ptr(),
            &startup.StartupInfo,
            &mut info,
        )
    })?;
    Ok(unsafe {
        (OwnedHandle::from_raw_handle(info.hProcess), OwnedHandle::from_raw_handle(info.hThread))
    })
}

fn verify_lpac(process: HANDLE, expected_sid: PSID, scratch: Option<&OwnedHandle>) -> io::Result<()> {
    let token = process_token(process, TOKEN_QUERY | TOKEN_DUPLICATE)?;
    let mut information = [0usize; 32];
    query_token(&token, TokenAppContainerSid, &mut information)?;
    let sid = unsafe {
        (*information.as_ptr().cast::<TOKEN_APPCONTAINER_INFORMATION>()).TokenAppContainer
    };
    if sid.is_null() || unsafe { EqualSid(sid, expected_sid) } == 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unexpected Windows AppContainer SID",
        ));
    }
    query_token(&token, TokenCapabilities, &mut information)?;
    let count = unsafe { (*information.as_ptr().cast::<TOKEN_GROUPS>()).GroupCount };
    if count != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unexpected Windows AppContainer capabilities",
        ));
    }

    // Exercise the access decision that distinguishes an LPAC. Use a positive
    // control with its actual package SID to rule out an unrelated token denial.
    let mut impersonation = null_mut();
    check(unsafe {
        DuplicateToken(token.as_raw_handle(), SecurityImpersonation, &mut impersonation)
    })?;
    let impersonation = unsafe { OwnedHandle::from_raw_handle(impersonation) };
    let sid = sid_string(expected_sid)?;
    let sid = String::from_utf16_lossy(unsafe { null_terminated(sid.0.cast()) });
    let package_grant = format!("O:SYG:SYD:P(A;;0x1;;;AU)(A;;0x1;;;{sid})");
    let all_app_grant = "O:SYG:SYD:P(A;;0x1;;;AU)(A;;0x1;;;AC)";
    if !token_can_read(&impersonation, &package_grant)?
        || token_can_read(&impersonation, all_app_grant)?
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Windows did not apply the LPAC access policy",
        ));
    }
    if let Some(scratch) = scratch {
        let mut descriptor = LocalMemory(null_mut());
        let result = unsafe {
            GetSecurityInfo(
                scratch.as_raw_handle(), SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                null_mut(), null_mut(), null_mut(), null_mut(), &mut descriptor.0,
            )
        };
        if result != 0 {
            return Err(io::Error::from_raw_os_error(result as i32));
        }
        // FILE_LIST_DIRECTORY | FILE_ADD_FILE | FILE_TRAVERSE.
        if !token_has_access(&impersonation, &descriptor, 0x23)?
            || token_has_access(&impersonation, &descriptor, WRITE_DAC)?
            || token_has_access(&impersonation, &descriptor, WRITE_OWNER)?
        {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "unexpected LPAC scratch permissions"));
        }
    }
    Ok(())
}

fn token_can_read(token: &OwnedHandle, sddl: &str) -> io::Result<bool> {
    let descriptor = security_descriptor(sddl)?;
    token_has_access(token, &descriptor, 1)
}

fn token_has_access(token: &OwnedHandle, descriptor: &LocalMemory, access: u32) -> io::Result<bool> {
    let mapping =
        GENERIC_MAPPING { GenericRead: 1, GenericWrite: 2, GenericExecute: 4, GenericAll: 7 };
    let mut privileges = PRIVILEGE_SET::default();
    let mut size = size_of::<PRIVILEGE_SET>() as u32;
    let mut granted = 0;
    let mut allowed = 0;
    check(unsafe {
        AccessCheck(
            descriptor.0,
            token.as_raw_handle(),
            access,
            &mapping,
            &mut privileges,
            &mut size,
            &mut granted,
            &mut allowed,
        )
    })?;
    Ok(allowed != 0 && granted & access == access)
}

fn process_token(process: HANDLE, access: u32) -> io::Result<OwnedHandle> {
    let mut token = null_mut();
    check(unsafe { OpenProcessToken(process, access, &mut token) })?;
    Ok(unsafe { OwnedHandle::from_raw_handle(token) })
}

fn query_token<T>(
    token: &OwnedHandle,
    class: TOKEN_INFORMATION_CLASS,
    buffer: &mut [T],
) -> io::Result<()> {
    let mut size = 0;
    check(unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            class,
            buffer.as_mut_ptr().cast(),
            size_of_val(buffer) as u32,
            &mut size,
        )
    })
}

struct LocalMemory(*mut std::ffi::c_void);

impl Drop for LocalMemory {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0) };
    }
}

fn sid_string(sid: PSID) -> io::Result<LocalMemory> {
    let mut text = null_mut();
    check(unsafe { ConvertSidToStringSidW(sid, &mut text) })?;
    Ok(LocalMemory(text.cast()))
}

fn logon_pipe_descriptor() -> io::Result<LocalMemory> {
    let token = process_token(unsafe { GetCurrentProcess() }, TOKEN_QUERY)?;
    // TokenLogonSid returns one SID_AND_ATTRIBUTES and its trailing SID.
    let mut groups = [0usize; 32];
    query_token(&token, TokenLogonSid, &mut groups)?;
    let groups = unsafe { &*groups.as_ptr().cast::<TOKEN_GROUPS>() };
    if groups.GroupCount != 1 || groups.Groups[0].Sid.is_null() {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "missing Windows logon SID"));
    }
    let sid = sid_string(groups.Groups[0].Sid)?;
    let sid = String::from_utf16_lossy(unsafe { null_terminated(sid.0.cast()) });
    // Disable implicit owner WRITE_DAC so the same account in another logon
    // cannot reopen the pipe by claiming owner access.
    security_descriptor(&format!("D:P(A;;GA;;;{sid})(A;;RC;;;OW)"))
}

fn security_descriptor(sddl: &str) -> io::Result<LocalMemory> {
    let sddl = wide(OsStr::new(sddl))?;
    let mut descriptor = null_mut();
    check(unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    })?;
    Ok(LocalMemory(descriptor))
}

fn pipe(
    nonce: &str,
    suffix: &str,
    mode: u32,
    client_access: u32,
    descriptor: &LocalMemory,
) -> io::Result<(OwnedHandle, OwnedHandle)> {
    let name = wide(OsStr::new(&format!(r"\\.\pipe\ShiJu.ACP.{nonce}.{suffix}")))?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    let server = pipe_handle(unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            mode | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
            PIPE_REJECT_REMOTE_CLIENTS,
            1,
            65536,
            65536,
            0,
            &attributes,
        )
    })?;
    let client = pipe_handle(unsafe {
        CreateFileW(
            name.as_ptr(),
            client_access,
            0,
            null(),
            OPEN_EXISTING,
            SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
            null_mut(),
        )
    })?;
    let mut pid = 0;
    check(unsafe { GetNamedPipeClientProcessId(server.as_raw_handle(), &mut pid) })?;
    if pid != unsafe { GetCurrentProcessId() } {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unexpected private pipe peer",
        ));
    }
    Ok((server, client))
}

fn pipe_handle(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn check(result: i32) -> io::Result<()> {
    if result == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

fn nonce() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    let result = unsafe {
        BCryptGenRandom(
            null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if result < 0 {
        return Err(io::Error::other(format!("Windows random source failed: {result:#x}")));
    }
    Ok(format!("{:032x}", u128::from_ne_bytes(bytes)))
}

fn hresult(result: i32) -> io::Error {
    if (result as u32 & 0xffff_0000) == 0x8007_0000 {
        io::Error::from_raw_os_error(result & 0xffff)
    } else {
        io::Error::other(format!("Windows AppContainer setup failed: {result:#x}"))
    }
}

fn system_directory(get: unsafe extern "system" fn(*mut u16, u32) -> u32) -> io::Result<PathBuf> {
    let mut buffer = vec![0u16; 32768];
    let length = unsafe { get(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if length == 0 {
        return Err(io::Error::last_os_error());
    }
    if length >= buffer.len() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Windows system path is too long"));
    }
    Ok(PathBuf::from(OsString::from_wide(&buffer[..length])))
}

// The caller owns a live, NUL-terminated Windows string for the returned slice's lifetime.
unsafe fn null_terminated<'a>(ptr: *const u16) -> &'a [u16] {
    let length = (0..).take_while(|&i| unsafe { *ptr.add(i) != 0 }).count();
    unsafe { std::slice::from_raw_parts(ptr, length) }
}

fn wide(value: &OsStr) -> io::Result<Vec<u16>> {
    let mut result = value.encode_wide().collect::<Vec<_>>();
    if result.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "embedded NUL in Windows launch input",
        ));
    }
    result.push(0);
    Ok(result)
}

fn push_argument(command: &mut Vec<u16>, argument: &OsStr) -> io::Result<()> {
    let argument = wide(argument)?;
    let (quote, slash) = (b'"' as u16, b'\\' as u16);
    command.push(quote);
    let mut slashes = 0;
    for &unit in &argument[..argument.len() - 1] {
        if unit == slash {
            slashes += 1;
            continue;
        }
        let count = if unit == quote { slashes * 2 + 1 } else { slashes };
        command.extend(std::iter::repeat_n(slash, count));
        command.push(unit);
        slashes = 0;
    }
    command.extend(std::iter::repeat_n(slash, slashes * 2));
    command.push(quote);
    Ok(())
}

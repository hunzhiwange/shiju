//! Process tree ownership for Windows ACP launches.

use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle};
use std::time::Duration;

use tokio::process::{Child, Command};
use windows_sys::Win32::Foundation::{HANDLE, NTSTATUS};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtResumeProcess(process: HANDLE) -> NTSTATUS;
}

/// A private, non-inheritable Job Object that terminates its process tree when closed.
/// This is a lifecycle primitive. Callers enforce resource access separately.
pub struct WindowsJob(OwnedHandle);

impl WindowsJob {
    pub fn new() -> io::Result<Self> {
        // SAFETY: null attributes and name create an unnamed, non-inheritable handle.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the OS transferred ownership of this new job handle.
        let job = Self(unsafe { OwnedHandle::from_raw_handle(handle) });
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the handle and limits buffer remain valid for the call.
        let result = unsafe {
            SetInformationJobObject(
                job.0.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                std::ptr::addr_of!(limits).cast(),
                std::mem::size_of_val(&limits) as u32,
            )
        };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    /// Borrow the private job for atomic process assignment during an isolated launch.
    pub(crate) fn handle(&self) -> BorrowedHandle<'_> {
        self.0.as_handle()
    }

    /// Start a prepared Tokio command with its existing environment and stdio.
    /// The caller must retain this job for as long as the tree may run.
    pub fn spawn(&self, command: &mut Command) -> io::Result<Child> {
        command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED).kill_on_drop(true);
        let mut child = command.spawn()?;
        let assigned = (|| {
            let process =
                child.raw_handle().ok_or_else(|| io::Error::other("Missing ACP process handle"))?;
            // SAFETY: both handles are live. The child is still suspended.
            if unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), process) } == 0 {
                let error = io::Error::last_os_error();
                return Err(io::Error::new(
                    error.kind(),
                    format!("Unable to assign suspended ACP process to its Windows job: {error}"),
                ));
            }
            // SAFETY: the suspended process is now contained by the job.
            let status = unsafe { NtResumeProcess(process) };
            if status < 0 {
                return Err(io::Error::other(format!(
                    "Unable to resume contained ACP process: NTSTATUS {status:#x}"
                )));
            }
            Ok(())
        })();
        if let Err(error) = assigned {
            // A rejected nested job must never lead to an uncontained launch.
            let _ = child.start_kill();
            return Err(error);
        }
        Ok(child)
    }

    /// Terminate all members and confirm the job is empty within the given time.
    /// Closing the job still requests termination if the wait fails or is cancelled.
    pub async fn shutdown(self, grace: Duration) -> io::Result<()> {
        if self.active_processes()? == 0 {
            return Ok(());
        }
        // SAFETY: this handle refers only to this private job.
        if unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let deadline = tokio::time::Instant::now() + grace;
        loop {
            if self.active_processes()? == 0 {
                return Ok(());
            }
            let now = tokio::time::Instant::now();
            if now >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Windows ACP job still has active processes",
                ));
            }
            tokio::time::sleep_until(deadline.min(now + Duration::from_millis(20))).await;
        }
    }

    fn active_processes(&self) -> io::Result<u32> {
        let mut accounting = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: the handle and writable accounting buffer are valid for this call.
        let result = unsafe {
            QueryInformationJobObject(
                self.0.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                std::ptr::addr_of_mut!(accounting).cast(),
                std::mem::size_of_val(&accounting) as u32,
                std::ptr::null_mut(),
            )
        };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(accounting.ActiveProcesses)
    }
}
